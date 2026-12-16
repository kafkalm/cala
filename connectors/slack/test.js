import test from 'node:test';
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {copyFile,mkdtemp,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {SlackChat} from './channel.js';
import {card,button} from '../feishu/cards.js';
import {openState} from '../feishu/state.js';
import bolt from '@slack/bolt';

test('bundled Slack worker loads Bolt outside the checkout before requiring credentials',async t=>{
  const dir=await mkdtemp(join(tmpdir(),'cala-slack-'));
  t.after(()=>rm(dir,{recursive:true,force:true}));
  const worker=join(dir,'slack-worker.mjs');
  await copyFile(new URL('../dist/slack-worker.mjs',import.meta.url),worker);
  const result=spawnSync(process.execPath,[worker],{cwd:dir,env:{PATH:'',CALA_DATA_DIR:dir},encoding:'utf8'});
  assert.equal(result.status,1);
  assert.match(result.stderr.slice(-1500),/Error: Configure SLACK_BOT_TOKEN/);
});

test('native Slack buttons round trip, existing card is updated and replies are channel-scoped',async()=>{
  assert.equal(typeof bolt.App,'function');
  const state=openState(':memory:'),calls=[];
  const send=async p=>{calls.push(p);return {ts:'42.5'}};
  const chat=new SlackChat(null,{chat:{postMessage:send,update:send}},state,'test-installation');
  const action={op:'answer',response:{kind:'approval',action_id:'accept'}};
  const view=card('Approval','scope',[button('Allow',action)]);
  await chat.show('C1','request:R',view,{host:'H',task:'T',request:'R'});
  const value=calls[0].blocks.at(-1).elements[0].value;
  assert.deepEqual(state.get('action:C1:'+value),action);
  assert.equal(state.get('action:C2:'+value),undefined);
  assert.equal(state.get('message:C1:42.5').host,'H');
  await chat.show('C1','request:R',view,{host:'H',task:'T',request:'R'});
  assert.equal(calls.length,1);
  await chat.show('C1','request:R',card('Resolved','done'));
  assert.equal(calls[1].ts,'42.5');
});

test('Slack root-thread text answers select a pending question within that topic',async()=>{
  const state=openState(':memory:'), sent=[];
  const task=id=>({id,topic_id:'topic',title:id,status:'needs_input'});
  const request=id=>({id:'r'+id,task_id:id,interaction:{kind:'question',questions:[{id:'q',text:'Which?',allow_text:true,options:[]}]}});
  const snapshot={projects:[{id:'p'}],topics:[{id:'topic',project_id:'p',title:'Topic'}],tasks:[task('A'),task('B')],requests:[request('A')]};
  const bindings=[{kind:'chat',project_id:'p',target:'C'}];
  const api=async(path,body)=>{
    if(path==='/v1/snapshot')return snapshot;
    if(path.includes('/bindings'))return {bindings};
    sent.push({path,body});
  };
  let seq=0;
  const chat=new SlackChat(api,{chat:{postMessage:async()=>({ts:String(++seq)})}},state,'bot','default');
  chat.connection={platform:'slack'};chat.remoteChannels=async()=>[];
  await chat.sync(bindings[0],snapshot);
  const root=state.get('card:C:topic:topic').id;
  await chat.input('C','回答 first',root,'first');
  assert.equal(sent[0].path,'/v1/tasks/A/requests/rA/respond');
  snapshot.requests.push(request('B'));
  await chat.input('C','回答 second',root,'second');
  assert.equal(sent.length,1);
  const chooser=state.get('card:C:choose-question:second').id;
  await chat.input('C','',chooser,'click',{op:'answerThread',request:'rB'});
  assert.equal(sent[1].path,'/v1/tasks/B/requests/rB/respond');
  assert.equal(sent[1].body.response.answers[0].text,'second');
  snapshot.requests.pop();
  await assert.rejects(chat.input('C','',chooser,'stale',{op:'answerThread',request:'rB'}),/失效/);
});

test('captured provenance uses Slack message timestamp and retains quote when permalink is unavailable',async()=>{
 const calls=[];
 const chat=new SlackChat(null,{chat:{getPermalink:async args=>{calls.push(args);return {permalink:'https://team.slack.com/archives/C1/p123'}}}},null,'installation','default');
 chat.connection={platform:'slack',account:'default'};
 const source=await chat.captureSource('C1','123.456','Original report');
 assert.deepEqual(calls,[{channel:'C1',message_ts:'123.456'}]);
 assert.equal(source.external_id,'123.456');assert.equal(source.url,'https://team.slack.com/archives/C1/p123');
 chat.client.chat.getPermalink=async()=>{throw Error('unavailable')};
 const fallback=await chat.captureSource('C1','123.456','Original report');
 assert.equal(fallback.excerpt,'Original report');assert.equal(fallback.url,undefined);
});
