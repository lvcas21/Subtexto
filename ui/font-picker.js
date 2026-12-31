import {FONTS} from './caption-model.js';

export const DESIGNS = [
  {id:'headline',label:'Compacto',style:{font:'barlowcondensed',preset:'classic',size:5.5}},
  {id:'podcast',label:'Lectura con fondo',style:{font:'poppins',preset:'box',size:5.5}},
  {id:'social',label:'Editorial',style:{font:'patuaone',preset:'classic',size:5}},
  {id:'minimal',label:'Lectura limpia',style:{font:'poppins',preset:'classic',size:4.5}},
  {id:'comic',label:'Cómic',style:{font:'bangers',preset:'classic',size:7.5}},
  {id:'urban',label:'Urbano',style:{font:'russoone',preset:'classic',size:5.5}},
  {id:'brush',label:'Pincel',style:{font:'pacifico',preset:'classic',size:6.5}},
  {id:'retro',label:'Retro',style:{font:'shrikhand',preset:'classic',size:6}},
];
const groups = [
  ['Lectura',['poppins','barlowcondensed','patuaone']],
  ['Titulares',['anton','bebasneue','archivoblack','sigmarone','russoone']],
  ['Expresivas',['bangers','shrikhand','lilitaone','alfaslabone']],
  ['Manuscritas',['pacifico','caveatbrush']],
  ['Temáticas',['blackopsone','pressstart2p']],
  ['Del sistema',['arial','verdana','georgia','trebuchet','courier','impact']],
];

export function setupFontPicker({getStyle,getText,getFrame,apply}) {
  const $=id=>document.getElementById(id);
  const dialog=$('font-dialog');
  let frame='';
  function render() {
    const list=$('font-gallery'); list.replaceChildren();
    const filter=$('font-search').value.trim().toLocaleLowerCase();
    for(const [group,ids]of groups){
      const fonts=ids.filter(id=>FONTS[id].family.toLocaleLowerCase().includes(filter));
      if(!fonts.length)continue;
      const section=document.createElement('section');
      const heading=document.createElement('h3'); heading.textContent=group;
      const grid=document.createElement('div');grid.className='font-grid';
      section.append(heading,grid);
      for(const id of fonts){
        const font=FONTS[id];const button=document.createElement('button');button.type='button';button.className='font-card';button.dataset.font=id;
        button.setAttribute('aria-pressed',String(getStyle().font===id));
        const name=document.createElement('strong');name.textContent=font.family;name.style.fontFamily='"'+font.family+'"';name.style.fontWeight=font.weight;
        const sample=document.createElement('span');sample.className='font-sample';sample.textContent=$('font-sample-text').value || 'Así se ve tu subtítulo';
        sample.style.fontFamily='"'+font.family+'"';sample.style.fontWeight=font.weight;
        if(frame)sample.style.backgroundImage='linear-gradient(#0004,#0004), url("'+frame+'")';
        const detail=document.createElement('small');detail.textContent=font.file?'Incluida · sin descargas':'Fuente del sistema';
        button.append(name,sample,detail);
        button.addEventListener('click',()=>{apply({font:id});dialog.close();});grid.append(button);
      }
      list.append(section);
    }
    if(!list.childElementCount)list.textContent='No se encontraron fuentes con ese nombre.';
  }
  $('browse-fonts').addEventListener('click',()=>{
    $('font-search').value='';$('font-sample-text').value=getText().slice(0,80);
    frame=getFrame();render();dialog.showModal();
  });
  $('font-search').addEventListener('input',render);
  $('font-sample-text').addEventListener('input',render);
  for(const design of DESIGNS){
    const button=document.createElement('button');button.type='button';button.className='preset';button.dataset.design=design.id;
    const sample=document.createElement('span');sample.className='sample'+(design.style.preset==='box'?' sample-box':'');
    const text=document.createElement('b');text.textContent='Tu historia';text.style.fontFamily='"'+FONTS[design.style.font].family+'"';text.style.fontWeight=FONTS[design.style.font].weight;
    const label=document.createElement('span');label.textContent=design.label;sample.append(text);button.append(sample,label);
    button.addEventListener('click',()=>apply(design.style));$('presets').append(button);
  }
}
