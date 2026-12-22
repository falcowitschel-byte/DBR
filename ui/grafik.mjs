import {el, w, c, deutsch, kg} from './dom.mjs';

export function anteile(r,geraete) {
    const liste=geraete.map((h,i)=>({name:h.id,wert:h.nutz_w,art:'ton'+(i%4)}));
    if (r.rohr_w>.005) liste.push({name:'Rohrwärme',wert:r.rohr_w,art:'leitung'});
    if (r.fehlend_w>.01) liste.push({name:'Fehlend',wert:r.fehlend_w,art:'fehlend'});
    const gesamt=liste.reduce((a,b)=>a+b.wert,0);
    const balken=el('div','balken');
    balken.setAttribute('aria-hidden','true');
    const legende=el('ul','legende');
    for (const z of liste) {
        const farbe=el('span',z.art);
        if (z.wert>0 && gesamt) {
            farbe.style.width=(100*z.wert/gesamt)+'%';
            balken.append(farbe);
        }
        legende.append(el('li','',el('i',z.art),el('span','',z.name),el('strong','',w(z.wert))));
    }
    if (r.rohr_w<-.005) legende.append(el('li','',el('i','leitung'),el('span','','Abgabe an Rohr'),el('strong','',w(r.rohr_w))));
    return el('div','anteile',balken,legende);
}

function svg(tag,werte={},text=null) {
    const n=document.createElementNS('http://www.w3.org/2000/svg',tag);
    for (const [k,v] of Object.entries(werte)) n.setAttribute(k,String(v));
    if (text!==null) n.textContent=text;
    return n;
}

// Temperaturverlauf im Ring, Eintritt und Beimischung als getrennte Punkte.
export function ringgrafik(k) {
    const m=k.koerper.length;
    const werte=k.koerper.flatMap(h=>[h.ring_ein_c??h.ein_c,h.misch_c]);
    const unten=Math.floor(Math.min(...werte)/5)*5-1;
    const oben=Math.ceil(Math.max(...werte)/5)*5+1;
    const bild=svg('svg',{viewBox:'0 0 640 174',role:'img','aria-label':'Ringtemperatur entlang der Stationen'});
    const y=v=>20+(oben-v)*112/(oben-unten);
    const x=i=>52+i*550/(2*m-1);
    const text=(x,y,t,mitte=false)=>bild.append(svg('text',{x,y,fill:'currentColor','text-anchor':mitte?'middle':'start'},t));
    for (let t=unten+1;t<=oben-1;t+=5) {
        if (oben-unten>30 && t%10) continue;
        bild.append(svg('path',{d:`M48 ${y(t)}H610`,stroke:'var(--site-card-border)'}));
        text(4,y(t)+5,deutsch(t,0)+'°');
    }
    const punkte=werte.map((t,i)=>[x(i),y(t)].join(',')).join(' ');
    bild.append(svg('polyline',{points:punkte,stroke:'var(--brand-primary)',fill:'none','stroke-width':3}));
    for (const [i,t] of werte.entries()) {
        bild.append(svg('circle',{cx:x(i),cy:y(t),r:m>26?2:4,fill:'var(--brand-primary-text)'}));
        if (m<=6) text(x(i),y(t)+(i%2?21:-10),deutsch(t),true);
        if (!(i%2) && (i/2)%Math.ceil(m/16)===0) text((x(i)+x(i+1))/2,166,'HK '+(i/2+1),true);
    }
    return el('figure','ringbild',bild,el('figcaption','',
        'Eintritt und Mischtemperatur je Station. Ringstrom '+kg(k.kg_h)+'. Rücklauf '+c(k.aus_c)+'.'));
}
