import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import {createHash} from 'node:crypto';
import catalog from '../ui/assets/fonts/catalog.json' with {type:'json'};
import {FONTS} from '../ui/caption-model.js';
import {DESIGNS} from '../ui/font-picker.js';

// Check the actual shipped binary, rather than relying on the catalog's labels.
function table(bytes,tag) {
  for(let i=0;i<bytes.readUInt16BE(4);i++) {
    const offset=12+i*16;
    if(bytes.toString('ascii',offset,offset+4)===tag) return bytes.readUInt32BE(offset+8);
  }
  throw Error('Missing TrueType table: '+tag);
}
function glyph(bytes,point) {
  const base=table(bytes,'cmap');
  for(let i=0;i<bytes.readUInt16BE(base+2);i++) {
    const sub=base+bytes.readUInt32BE(base+4+i*8+4);
    if(bytes.readUInt16BE(sub)!==4)continue;
    const segments=bytes.readUInt16BE(sub+6)/2;
    for(let s=0;s<segments;s++) {
      const end=bytes.readUInt16BE(sub+14+s*2);
      const start=bytes.readUInt16BE(sub+16+segments*2+s*2);
      if(point<start||point>end)continue;
      const delta=bytes.readInt16BE(sub+16+segments*4+s*2);
      const rangeAddress=sub+16+segments*6+s*2;
      const range=bytes.readUInt16BE(rangeAddress);
      if(!range)return (point+delta)&65535;
      const index=bytes.readUInt16BE(rangeAddress+range+(point-start)*2);
      return index?(index+delta)&65535:0;
    }
  }
  return 0;
}
test('bundled fonts have reproducible binaries, correct weight, OFL and Spanish glyphs',()=>{
  assert.equal(catalog.length,16);
  assert.equal(new Set(catalog.map(font=>font.id)).size,16);
  for(const font of catalog) {
    const bytes=fs.readFileSync(new URL('../ui/assets/fonts/'+font.file,import.meta.url));
    assert.equal(bytes.readUInt32BE(0),0x00010000,font.file);
    assert.equal(createHash('sha256').update(bytes).digest('hex'),font.sha256);
    assert.equal(bytes.readUInt16BE(table(bytes,'OS/2')+4),font.weight,font.family);
    for(const letter of 'áéíóúüñÁÉÍÓÚÜÑ¿¡')assert(glyph(bytes,letter.codePointAt(0)),font.family+' missing '+letter);
    assert.match(fs.readFileSync(new URL('../ui/assets/fonts/'+font.license,import.meta.url),'utf8'),/SIL OPEN FONT LICENSE Version 1.1/i);
    assert.match(font.source,/github\.com\/google\/fonts\/tree\/[0-9a-f]{40}\/ofl\//);
    assert.equal(FONTS[font.id].family,font.family);
  }
});
test('export metrics come from each font and leave the earlier ones unchanged',()=>{
  const earlier=['anton','bebasneue','barlowcondensed','poppins','archivoblack','lilitaone','alfaslabone','patuaone'];
  assert.deepEqual(catalog.filter(font=>!font.export).map(font=>font.id),earlier);
  for(const font of catalog.filter(font=>font.export)) {
    const bytes=fs.readFileSync(new URL('../ui/assets/fonts/'+font.file,import.meta.url));
    const em=bytes.readUInt16BE(table(bytes,'head')+18),os2=table(bytes,'OS/2'),hhea=table(bytes,'hhea');
    const ascent=bytes.readUInt16BE(os2+74),descent=bytes.readUInt16BE(os2+76);
    const browser=bytes.readInt16BE(hhea+4)+bytes.readInt16BE(hhea+6);
    assert(Math.abs(font.export.scale-(ascent+descent)/em)<1e-4,font.family);
    assert(Math.abs(font.export.shift-(ascent-descent-browser)/2/em)<1e-4,font.family);
  }
});
test('every design uses a bundled font and changes only font, background and size',()=>{
  assert.equal(new Set(DESIGNS.map(design=>design.id)).size,DESIGNS.length);
  for(const {id,style} of DESIGNS) {
    assert.deepEqual(Object.keys(style).sort(),['font','preset','size'],id);
    assert(catalog.some(font=>font.id===style.font),id);
  }
});
