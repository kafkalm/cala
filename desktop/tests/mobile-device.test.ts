import assert from 'node:assert/strict';
import {test} from 'node:test';
import {mobileDevice} from '../src/shared/settings/mobileDevice.ts';

test('device map recognizes paired mobile clients without a Core', () => {
  assert.equal(mobileDevice('iPhone'), 'phone');
  assert.equal(mobileDevice('iPhone Duo'), 'duo');
  assert.equal(mobileDevice('iPad'), 'ipad');
  assert.equal(mobileDevice('Android'), 'android');
  assert.equal(mobileDevice('Cala iPhone'), 'phone');
  assert.equal(mobileDevice('Cala iPhone Duo'), 'duo');
  assert.equal(mobileDevice('Cala iPad'), 'ipad');
  assert.equal(mobileDevice('Cala Android'), 'android');
  assert.equal(mobileDevice('Android phone'), 'android');
  assert.equal(mobileDevice('iPhone build server'), undefined);
  assert.equal(mobileDevice('Cala desktop'), undefined);
});
