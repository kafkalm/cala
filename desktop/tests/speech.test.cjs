const test = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const {buildSync} = require('esbuild');
const code = buildSync({
  entryPoints:[path.join(__dirname,'../src/shared/session/speechResources.ts')],
  bundle:true,platform:'node',format:'cjs',write:false,
}).outputFiles[0].text;

function speech() {
  const mod={exports:{}},saved=new Map();
  new Function('module','exports','localStorage',code)(mod,mod.exports,{getItem:key=>saved.get(key)});
  return {...mod.exports,saved};
}

test('Mac picks installed speech and preserves an existing Whisper installation or explicit choice',async()=>{
  const {selectedSpeech,speechModel,modelKey,localeKey,saved,speechModels}=speech();
  assert.equal(await selectedSpeech(['zh_CN'],false),'apple:zh_CN');
  assert.equal(await selectedSpeech(['zh_CN'],true),speechModel);
  assert.equal(await selectedSpeech([],false),speechModel);
  saved.set(modelKey,'apple');
  saved.set(localeKey,'zh_TW');
  assert.equal(await selectedSpeech(['zh_CN','zh_TW'],true),'apple:zh_TW');
  saved.set(modelKey,speechModels[0].id);
  assert.equal(await selectedSpeech(['zh_CN'],true),speechModels[0].id);
});

test('each Whisper has its own cache manifest and Base keeps its legacy address',()=>{
  const {speechManifest,speechModel,speechModels}=speech();
  assert.equal(speechManifest(speechModel),'https://cala.local/speech-manifest');
  assert.equal(new Set(speechModels.map(m=>speechManifest(m.id))).size,speechModels.length);
});

test('auto detection scores language tokens only, then requests transcription using the checkpoint vocabulary',()=>{
  const {autoLanguage,whisperLanguage,whisperLanguageKey,saved}=speech();
  assert.equal(whisperLanguage(),'auto');
  saved.set(whisperLanguageKey,'zh');
  assert.equal(whisperLanguage(),'zh');
  const {decoder_input_ids,logits_processor:[prefix]}=autoLanguage({
    decoder_start_token_id:0,lang_to_id:{en:1,zh:2},task_to_id:{transcribe:3},no_timestamps_token_id:4,
  });
  assert.deepEqual(decoder_input_ids,[0]);
  const pick=ids=>{
    const {data}=prefix([ids],{data:Float32Array.of(9,1,2,3,4)});
    return data.indexOf(Math.max(...data));
  };
  assert.equal(pick([0n]),2);
  assert.equal(pick([0n,2n]),3);
  assert.equal(pick([0n,2n,3n]),4);
  assert.equal(pick([0n,2n,3n,4n]),0);
});
