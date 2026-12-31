import test from 'node:test';
import assert from 'node:assert/strict';
import { formatBytes, knownModel, modelChange, modelDetail, optionStatus, transcriptionRequest } from '../ui/transcription-model.js';

const parakeet = (state, more = {}) => ({state, inUse:false, error:null, downloadBytes:520_568_106, downloadedBytes:0, unpackBytes:693_484_445, unpackedBytes:0, requiredBytes:1_314_052_551, ...more});
const turbo = (state, more = {}) => ({state, inUse:false, error:null, downloadBytes:574_041_195, downloadedBytes:0, unpackBytes:0, unpackedBytes:0, requiredBytes:674_041_195, ...more});
const names = detail => detail.actions.map(([name]) => name);
const chosen = {selected:'parakeet'}, other = {selected:'base'};

test('un proyecto sin modelo, o con uno desconocido, usa Base', () => {
  for (const value of [undefined, null, '', 'otro', 'toString', 7]) assert.equal(knownModel(value), 'base');
  assert.equal(knownModel('turbo'), 'turbo');
});

test('Parakeet nunca recibe un idioma y Whisper conserva el elegido', () => {
  assert.deepEqual(transcriptionRequest('parakeet', 'pt'), {model:'parakeet', language:'auto'});
  assert.deepEqual(transcriptionRequest('turbo', 'pt'), {model:'turbo', language:'pt'});
  assert.deepEqual(transcriptionRequest('base', 'auto'), {model:'base', language:'auto'});
});

test('los tamaños usan unidades decimales y coma', () => {
  assert.equal(formatBytes(520_568_106), '520,6 MB');
  assert.equal(formatBytes(574_041_195), '574 MB');
  assert.equal(formatBytes(1_314_052_551, Math.ceil), '1,32 GB');
  assert.equal(formatBytes(820_990_000, Math.floor), '820,9 MB');
  assert.equal(formatBytes(1_234_000_000_000), '1234 GB');
});

test('describe cada modelo antes de descargarlo', () => {
  assert.equal(modelDetail('base', undefined, chosen).title, 'Incluido con Subtexto');
  assert.deepEqual(names(modelDetail('base', undefined, chosen)), ['use']);
  const fast = modelDetail('parakeet', parakeet('available'), other);
  assert.equal(fast.title, 'Disponible para descargar');
  assert.equal(fast.texts.join(' '), 'Descarga de 520,6 MB. Ocupa unos 694 MB en disco y funciona sin conexión una vez instalado. Detecta el idioma automáticamente.');
  const slow = modelDetail('turbo', turbo('available'), other);
  assert.equal(slow.title, 'Muy lento en la mayoría de los equipos');
  assert.match(slow.texts[0], /Elegir el idioma del video acorta la espera\. Descarga de 574 MB/);
  assert.doesNotMatch(JSON.stringify([fast, slow]), /CPU/);
  assert.equal(optionStatus('parakeet', parakeet('available'), other), '520,6 MB');
});

test('una preferencia que falta ofrece descargarla o usar Base', () => {
  const missing = modelDetail('parakeet', parakeet('available'), chosen);
  assert.equal(missing.title, 'No disponible');
  assert.deepEqual(names(missing), ['download', 'use-base']);
  assert.equal(optionStatus('parakeet', parakeet('available'), chosen), 'No disponible');
  assert.deepEqual(names(modelDetail('parakeet', parakeet('damaged'), chosen)), ['download', 'use-base', 'ask-remove']);
});

test('descargar no activa el modelo y no se retira mientras se usa', () => {
  assert.deepEqual(names(modelDetail('parakeet', parakeet('installed'), other)), ['use', 'ask-remove']);
  const busy = modelDetail('turbo', turbo('verifying', {inUse:true}), {selected:'turbo'});
  assert.deepEqual(names(busy), []);
  assert.match(busy.texts.join(' '), /Este modelo se está usando/);
});

test('el progreso es indeterminado cuando no hay total', () => {
  const {progress} = modelDetail('parakeet', parakeet('downloading', {downloadedBytes:218_700_000}), other);
  assert.equal(progress.text, '218,7 de 520,6 MB');
  assert.equal(Math.floor(progress.value), 42);
  assert.equal(modelDetail('turbo', turbo('extracting'), other).progress.value, null);
  assert.deepEqual(names(modelDetail('turbo', turbo('activating'), other)), []);
});

test('explica la falta de espacio y omite las cifras desconocidas', () => {
  const outcome = {kind:'space'};
  assert.equal(modelDetail('parakeet', parakeet('available'), {...other, outcome, freeBytes:820_000_000}).texts[0],
    'Se necesitan 1,32 GB libres para instalar Parakeet. Hay 820 MB disponibles. Libera espacio y vuelve a intentarlo.');
  assert.equal(modelDetail('parakeet', parakeet('available', {requiredBytes:0}), {...other, outcome}).texts[0], 'Libera espacio y vuelve a intentarlo.');
  // It is forgotten once there is room.
  assert.equal(modelChange('parakeet', parakeet('available'), parakeet('available'), outcome, 2e9).outcome, null);
});

test('muestra el motivo del servidor y resume los fallos de red', () => {
  const texts = error => modelDetail('parakeet', parakeet('available', {error}), other).texts;
  assert.deepEqual(texts('La descarga se interrumpió. Comprueba la conexión y vuelve a intentarlo.'), ['Comprueba tu conexión y vuelve a intentarlo.']);
  assert.deepEqual(texts('El archivo descargado no coincide con el original. Se descartó por seguridad.'), ['El archivo descargado no coincide con el original. Se descartó por seguridad.']);
});

test('anuncia cada etapa una vez y distingue cancelar, fallar y terminar', () => {
  const change = (before, after, outcome) => modelChange('parakeet', before && parakeet(before), parakeet(after), outcome);
  assert.equal(change(null, 'installed').message, '');
  assert.equal(change('downloading', 'downloading').message, '');
  assert.equal(change('downloading', 'extracting').message, 'Preparando la instalación…');
  assert.deepEqual(change('extracting', 'installed'), {outcome:null, message:'Parakeet descargado', final:true});
  assert.deepEqual(change('cancelling', 'available').outcome, {kind:'cancelled'});
  // Too late to cancel.
  assert.equal(change('cancelling', 'installed').message, 'Parakeet descargado');
  assert.equal(modelChange('parakeet', parakeet('downloading'), parakeet('available', {error:'Fallo.'})).message, 'No se pudo descargar Parakeet. Fallo.');
  // Installed by another window when asking for the download.
  assert.deepEqual(change('downloading', 'installed', {kind:'error', message:'Este modelo ya está instalado.'}), {outcome:null, message:'Parakeet descargado', final:true});
  assert.equal(change('removing', 'available').message, 'Modelo retirado');
  // It was not removed.
  for (const state of ['installed', 'damaged']) assert.equal(change('removing', state).message, '');
});

test('el motivo de una acción rechazada se muestra una vez en cualquier estado', () => {
  const blocked = 'Este modelo se está usando. Espera a que termine la transcripción.';
  const states = ['available', 'downloading', 'extracting', 'activating', 'cancelling', 'installed', 'verifying', 'damaged', 'removing'];
  for (const note of ['Este modelo ya se está descargando.', blocked]) {
    const outcomes = [null, {kind:'cancelled'}, {kind:'error', message:note}, {kind:'error', message:'Otro fallo.'}];
    for (const state of states) for (const inUse of [false, true]) for (const error of [null, note, 'Otro fallo.'])
      for (const outcome of outcomes) for (const selected of ['base', 'parakeet', 'turbo']) for (const [id, make] of [['parakeet', parakeet], ['turbo', turbo]]) {
        const {texts} = modelDetail(id, make(state, {inUse, error}), {selected, outcome, note});
        assert.equal(texts.filter(text => text === note).length, 1, JSON.stringify([id, state, inUse, error, outcome, selected, texts]));
      }
  }
  // The advice for these failures replaces the message of the server.
  for (const outcome of [{kind:'space', message:'No hay espacio.'}, {kind:'error', message:'Falló la conexión.'}]) {
    assert.equal(modelDetail('parakeet', parakeet('available'), {...other, outcome, note:outcome.message}).texts.length, 1);
  }
});
