import test from 'node:test';
import assert from 'node:assert/strict';
import {radarConnections} from '../src/shared/projects/radarData.ts';

const space={feishu_account:'default'};
const feishu={id:'default',name:'Work'};
const lark={id:'lark',name:'Team'};

test('a seeded Space ID does not create a connection missing from the catalog',()=>{
  assert.deepEqual(radarConnections([],space,''),{choices:[],connection:undefined,hasProjectGroup:false});
  assert.deepEqual(radarConnections([lark],space,''),{choices:[lark],connection:lark,hasProjectGroup:false});
});

test('each configured account appears once and selection respects Space access',()=>{
  const accounts=[lark,feishu];
  assert.deepEqual(radarConnections(accounts,space,'','lark'),{choices:accounts,connection:feishu,hasProjectGroup:true});
  assert.equal(radarConnections(accounts,space,'lark').connection,lark);
  assert.deepEqual(radarConnections(accounts,{...space,feishu_connections:['lark']},'default','default'),{choices:[lark],connection:lark,hasProjectGroup:false});
  assert.equal(radarConnections(accounts,{...space,feishu_connections:[]},'').connection,undefined);
});
