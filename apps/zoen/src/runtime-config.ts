import app from '../app.json';
import { publicConfig } from './public-config';
import { providerConfiguration } from './auth/configuration';

const config = publicConfig();
export const identityProviders = providerConfiguration(config.auth, app.expo.ios.bundleIdentifier);
export const relayUrl = config.relayUrl;
