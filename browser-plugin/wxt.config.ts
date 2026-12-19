import { defineConfig } from 'wxt'

export default defineConfig({
  srcDir: 'src',
  outDir: 'dist',
  manifest: {
    name: 'ZSA Voting Keychain',
    description: 'Zconnect wallet for ZSA historical balance proofs',
    version: '0.1.0',
    manifest_version: 3,
    action: { default_title: 'ZSA Voting Keychain' },
    permissions: ['storage', 'activeTab'],
    host_permissions: ['https://zsa.methyl.cc/*', 'http://127.0.0.1:3101/*'],
    web_accessible_resources: [{
      resources: ['injected.js'],
      matches: ['<all_urls>']
    }]
  }
})
