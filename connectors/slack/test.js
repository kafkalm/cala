import test from 'node:test';
import assert from 'node:assert/strict';
import {SlackChat} from './channel.js';
import {card,button} from '../feishu/cards.js';
import {openState} from '../feishu/state.js';
import bolt from '@slack/bolt';

test('native Slack buttons round trip, existing card is updated and replies are channel-scoped',async()=>{
  assert.equal(typeof bolt.App,'function');
  const state=openState(':memory:'),calls=[];
  const send=async p=>{calls.push(p);return {ts:'42.5'}};
  const chat=new SlackChat(null,{chat:{postMessage:send,update:send}},state,'test-installation');
  const action={op:'answer',response:{decision:'accept'}};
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
