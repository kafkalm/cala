const {test}=require('node:test');const assert=require('node:assert/strict');
const {connectGmail}=require('../gmail-connect.cjs');
test('Google callback validates state and forwards code to the same Core',async()=>{
 let redirect,finished;
 const result=await connectGmail(async(path,method,body)=>{
  if(path.endsWith('/start')){redirect=body.redirect_uri;return {state:'test-state',authorization_url:'https://accounts.google.com/test'}}
  finished=body;return {address:'fixture@example.com'};
 },async()=>{
  assert.equal((await fetch(redirect+'?state=wrong&code=ignored')).status,400);
  assert.equal((await fetch(redirect+'?state=test-state&code=fixture')).status,200);
 });
 assert.deepEqual(finished,{state:'test-state',code:'fixture'});assert.equal(result.address,'fixture@example.com');
});
test('Google denial does not exchange credentials',async()=>{
 let redirect;
 await assert.rejects(connectGmail(async(path,method,body)=>{assert.ok(path.endsWith('/start'));redirect=body.redirect_uri;return {state:'test-state',authorization_url:'https://accounts.google.com/test'}},async()=>{await fetch(redirect+'?state=test-state&error=access_denied')}),/access_denied/);
});
