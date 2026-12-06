import defaults from '../config/identity-providers.json' with { type: 'json' };

// Expo inlines each public environment variable at its literal property access.
export function publicConfig() {
  return {
    relayUrl: process.env.EXPO_PUBLIC_ZOEN_RELAY_URL?.trim() || defaults.relayUrl,
    auth: {
      googleIosClientId:
        process.env.EXPO_PUBLIC_GOOGLE_IOS_CLIENT_ID?.trim() ?? defaults.googleIosClientId,
      googleAndroidClientId: process.env.EXPO_PUBLIC_GOOGLE_ANDROID_CLIENT_ID?.trim(),
      googleWebClientId:
        process.env.EXPO_PUBLIC_GOOGLE_WEB_CLIENT_ID?.trim() ?? defaults.googleWebClientId,
      appleServiceId: process.env.EXPO_PUBLIC_APPLE_SERVICE_ID?.trim(),
      appleRedirectUri: process.env.EXPO_PUBLIC_APPLE_REDIRECT_URI?.trim(),
    },
  };
}
