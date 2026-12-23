use super::{number, technik::Circuit};
use serde::{Deserialize, Serialize};

// Danfoss AF179586475449de-DE0101, S. 30. RA 2000, Eck und Durchgang.
// Tabellenwerte sind kv bei Xp, nicht kvs bei vollem Hub.
pub const TYPES: [&str; 6] = [
    "Nur Sollwert",
    "RA-N 10 · 013G0031/32",
    "RA-N 15 · 013G0033/34",
    "RA-N 20 · 013G0035/36",
    "IMI Eclipse 4381/82/84/85",
    "IMI Eclipse 4383/86",
];
const KV: [[[f64; 8]; 2]; 3] = [
    [
        [0.04, 0.09, 0.14, 0.21, 0.23, 0.27, 0.28, 0.34],
        [0.04, 0.09, 0.16, 0.25, 0.32, 0.38, 0.42, 0.56],
    ],
    [
        [0.04, 0.09, 0.15, 0.22, 0.28, 0.33, 0.36, 0.43],
        [0.04, 0.09, 0.16, 0.25, 0.36, 0.43, 0.52, 0.73],
    ],
    [
        [0.10, 0.16, 0.23, 0.30, 0.36, 0.42, 0.50, 0.59],
        [0.10, 0.16, 0.24, 0.33, 0.44, 0.56, 0.73, 1.04],
    ],
];
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Connection {
    pub supply: u16,
    pub back: u16,
    pub valve: u8,
    pub two_k: bool,
}
pub struct Setting {
    pub label: &'static str,
    pub kv: f64,
    pub drop: f64,
}
impl Connection {
    pub fn minimum(&self, c: &Circuit) -> f64 {
        if self.valve >= 4 {
            return c.valve.max(if c.liters >= 100. { 15. } else { 10. });
        }
        (1..=8)
            .rev()
            .filter_map(|i| self.drop(c, i))
            .find(|v| *v >= c.valve && *v <= 60.)
            .unwrap_or(c.valve)
    }
    fn drop(&self, c: &Circuit, i: usize) -> Option<f64> {
        let row = KV.get(self.valve.checked_sub(1)? as usize)?;
        Some(100. * (c.liters / 1000. / row[usize::from(self.two_k)][i - 1]).powi(2))
    }
    fn eclipse(&self, c: &Circuit, dp: f64, t: f64) -> String {
        let max = if self.valve == 4 { 150. } else { 170. };
        let name = TYPES[self.valve as usize];
        if !(10. ..=max).contains(&c.liters) || dp + 1e-8 < self.minimum(c) || dp > 60. || t > 120.
        {
            return format!(
                "{name} · Durchfluss, Temperatur oder Differenzdruck außerhalb des Einsatzbereichs."
            );
        }
        let alarm = if dp > 35. {
            " Differenzdruck über 35 kPa. Teillast prüfen."
        } else {
            ""
        };
        format!(
            "{name} · Einstellung {} · {} l/h · verfügbar {} kPa · mindestens {} kPa.{alarm}",
            number(c.liters / 10., 2),
            number(c.liters, 2),
            number(dp, 2),
            number(self.minimum(c), 2)
        )
    }
    pub fn setting(&self, c: &Circuit, available: f64) -> Option<Setting> {
        let series = KV.get(self.valve.checked_sub(1)? as usize)?;
        let row = series[usize::from(self.two_k)];
        for (kv, label) in row.iter().zip(["1", "2", "3", "4", "5", "6", "7", "N"]) {
            let drop = 100. * (c.liters / 1000. / kv).powi(2);
            if drop >= c.valve - 1e-8 && drop <= available.min(60.) + 1e-8 {
                return Some(Setting {
                    label,
                    kv: *kv,
                    drop,
                });
            }
        }
        None
    }
    pub fn result(&self, c: &Circuit, available: f64, flow: f64) -> String {
        if self.valve == 0 {
            return "Ventiltyp offen".into();
        }
        if self.valve >= 4 {
            return self.eclipse(c, available, flow);
        }
        let description = format!(
            "Danfoss {} · RA 2000 · Xp {} K",
            TYPES[self.valve as usize],
            if self.two_k { 2 } else { 1 }
        );
        if flow > 120. || available > 60. {
            return format!(
                "{description} · Einsatzgrenze überschritten. Druck oder Temperatur senken."
            );
        }
        let Some(s) = self.setting(c, available) else {
            return format!(
                "{description} · Keine passende Stufe im Druckbereich. Armatur oder Auslegungsdruck prüfen."
            );
        };
        let extra = (available - s.drop).max(0.);
        let deviation = 100. * ((available / s.drop).sqrt() - 1.);
        let mut out = format!(
            "{description} · Stufe {} · kv {} m³/h · Ventil {} kPa",
            s.label,
            number(s.kv, 2),
            number(s.drop, 2)
        );
        if extra > 0.005 {
            out += &format!(
                " · Zusätzlich {} kPa abgleichen. Ohne Drosselung am verfügbaren Ventildruck +{} %.",
                number(extra, 2),
                number(deviation, 1)
            );
        }
        if available > 20. {
            out += " Geräusch und Teillast prüfen.";
        }
        out
    }
}

// Grundfos Datenheft 98297243, 08/2017, S. 21, 23, 25 und 31–32.
// Horizontale CP-Abschnitte, nach unten begrenzter nutzbarer Durchfluss.
// Keine Verlängerung der CP-Stufen auf den abfallenden Teil der Kennlinie.
#[derive(Clone, Copy)]
pub struct Pump {
    pub model: &'static str,
    pub code: &'static str,
    pub stage: usize,
    pub head: f64,
    pub max: f64,
}
impl Pump {
    pub fn pressure(self) -> f64 {
        self.head * 9.81 * 0.992
    }
    pub fn text(self) -> String {
        format!(
            "Grundfos ALPHA2 {} · {} · {} · {} m · {} kPa · bis {} l/h im angesetzten Konstantdruckbereich",
            self.model,
            self.code,
            if self.stage == 0 {
                "Konstantdruck manuell".into()
            } else {
                format!("CP{}", self.stage)
            },
            number(self.head, 1),
            number(self.pressure(), 2),
            number(self.max, 0)
        )
    }
}
// Grundfos 93491781 (09/2025), S. 21–27 und 31. DACH 180 mm.
// Manuelle Konstantdruckpunkte innerhalb der Kennfelder, keine CP-Stufennummern.
pub fn series(go: bool, liters: f64, kpa: f64) -> Option<Pump> {
    if !go {
        return choose(liters, kpa);
    }
    let models = [
        (
            "GO 25-40",
            "93074249",
            [(1.2, 2000.), (2., 1400.), (3., 700.)],
        ),
        (
            "GO 25-60",
            "93074240",
            [(1.5, 2700.), (3., 1900.), (4.5, 1100.)],
        ),
        (
            "GO 25-75",
            "93094220",
            [(2., 3900.), (4., 2800.), (6., 1800.)],
        ),
        (
            "GO 25-90",
            "93074232",
            [(2.5, 4000.), (5., 3000.), (7., 2000.)],
        ),
    ];
    models
        .into_iter()
        .flat_map(|(model, code, levels)| {
            levels.into_iter().map(move |(head, max)| Pump {
                model,
                code,
                head,
                max,
                stage: 0,
            })
        })
        .find(|p| liters > 0. && liters <= p.max && p.pressure() >= kpa)
}
pub fn choose(liters: f64, kpa: f64) -> Option<Pump> {
    let models = [
        (
            "25-40",
            "99260497",
            [(1.2, 2100.), (2.1, 1400.), (3., 800.)],
        ),
        (
            "25-60",
            "99261730",
            [(1.5, 2900.), (3., 2000.), (4.5, 1200.)],
        ),
        ("25-80", "99261732", [(2., 3300.), (4., 2200.), (6., 1300.)]),
    ];
    for (model, code, levels) in models {
        for (i, (head, max)) in levels.into_iter().enumerate() {
            let p = Pump {
                model,
                code,
                stage: i + 1,
                head,
                max,
            };
            if liters > 0. && liters <= max && p.pressure() >= kpa {
                return Some(p);
            }
        }
    }
    None
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn check_danfoss_and_imi() {
        let mut c = Circuit {
            liters: 45.,
            speed: 0.,
            pipe_kpa: 1.,
            valve: 5.,
            count: 1.,
        };
        let mut link = Connection {
            valve: 2,
            ..Default::default()
        };
        let s = link.setting(&c, 10.).unwrap();
        assert_eq!(s.label, "3");
        assert!((s.drop - 9.).abs() < 1e-8);
        assert!(link.result(&c, 10., 55.).contains("1,00 kPa"));
        assert!(link.result(&c, 9., 55.).contains("Stufe 3"));
        assert!(link.result(&c, 8., 55.).contains("Keine passende"));
        assert!(link.result(&c, 26., 55.).contains("Geräusch"));
        assert!(link.result(&c, 62., 55.).contains("Einsatzgrenze"));
        link.two_k = true;
        assert_eq!(link.setting(&c, 10.).unwrap().kv, 0.16);
        link.valve = 4;
        assert!(link.result(&c, 10., 55.).contains("4,50"));
        c.liters = 160.;
        assert!(link.result(&c, 20., 55.).contains("außerhalb"));
        link.valve = 5;
        assert!(link.result(&c, 15., 55.).contains("16,00"));
        assert!(link.result(&c, 14., 55.).contains("außerhalb"));
        assert!(link.result(&c, 36., 55.).contains("Teillast"));
    }
    #[test]
    fn cp_bounds() {
        assert!(choose(3301., 5.).is_none());
        assert!(choose(0., 2.).is_none());
        assert!(choose(100., 59.).is_none());
        assert_eq!(choose(1400., 20.).unwrap().stage, 2);
        assert_eq!(choose(1401., 20.).unwrap().model, "25-60");
        assert_eq!(choose(1200., 52.).unwrap().stage, 3);
    }
}
