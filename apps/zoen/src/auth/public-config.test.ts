import assert from 'node:assert/strict';
import test from 'node:test';
import defaults from '../../config/identity-providers.json' with { type: 'json' };
import { publicConfig } from '../public-config.ts';

test('public relay and auth overrides use the manifest defaults and whitespace rules', (t) => {
  t.mock.property(process, 'env', { ...process.env });
  delete process.env.EXPO_PUBLIC_ZOEN_RELAY_URL;
  delete process.env.EXPO_PUBLIC_GOOGLE_IOS_CLIENT_ID;
  delete process.env.EXPO_PUBLIC_APPLE_REDIRECT_URI;
  assert.equal(publicConfig().relayUrl, defaults.relayUrl);
  assert.equal(publicConfig().auth.googleIosClientId, defaults.googleIosClientId);
  assert.equal(publicConfig().auth.appleRedirectUri, undefined);

  process.env.EXPO_PUBLIC_ZOEN_RELAY_URL = '  ';
  process.env.EXPO_PUBLIC_GOOGLE_IOS_CLIENT_ID = '  ';
  assert.equal(publicConfig().relayUrl, defaults.relayUrl);
  assert.equal(publicConfig().auth.googleIosClientId, '');

  process.env.EXPO_PUBLIC_ZOEN_RELAY_URL = ' https://relay.example ';
  process.env.EXPO_PUBLIC_APPLE_REDIRECT_URI = ' https://app.example/auth ';
  assert.equal(publicConfig().relayUrl, 'https://relay.example');
  assert.equal(publicConfig().auth.appleRedirectUri, 'https://app.example/auth');
});
