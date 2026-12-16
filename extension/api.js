// The WebExtension API: Firefox's promise-based `browser`, else Chrome's `chrome`
// (which also returns promises in Manifest V3).
export const ext = globalThis.browser ?? globalThis.chrome;
