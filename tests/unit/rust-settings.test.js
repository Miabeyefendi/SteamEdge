// The Rust version has the same settings: rust/app/settings-defaults.json holds the values of src/core/settingsDefaults.js, rust/app/account-defaults.json what
// src/backend/accountdata.js keeps per account and the statistics of main.js, rust/app/key-migration.json the old key names and setting values of
// src/core/keyMigration.js and src/backend/settingsstore.js. After a change there, write them again:
// node tests/unit/rust-settings.test.js --write. Run with `npm test` (tests/run.js).
const fs = require('fs');
const path = require('path');
const root = path.join(__dirname, '..', '..');

const account = require('../../src/backend/accountdata')({ CONFIG_DIR: '', accounts: new Map(), path, settings: {} });
const statsText = /const DEFAULT_STATS = (\{[\s\S]*?\n\});/.exec(fs.readFileSync(path.join(root, 'main.js'), 'utf8'))[1];
const stats = { ...new Function('return ' + statsText)(), since: null };
const keys = require('../../src/core/keyMigration');
const literal = (file, name) => new Function('return ' + new RegExp('const ' + name + ' = ([^;]*);').exec(fs.readFileSync(path.join(root, file), 'utf8'))[1])();
const files = {
  'settings-defaults.json': require('../../src/core/settingsDefaults'),
  'account-defaults.json': { own: account.ACCOUNT_SETTING_KEYS, scoped: account.ACCOUNT_SCOPED_SETTINGS, data: account.accountData(null), stats },
  'key-migration.json': {
    oldToNew: keys.OLD_TO_NEW, kindToNew: literal('src/core/keyMigration.js', 'KIND_TO_NEW'), oldSettingValues: keys.OLD_SETTING_VALUES,
    removedSettings: literal('src/backend/settingsstore.js', 'REMOVED_SETTINGS'), achDelayChoices: literal('src/backend/settingsstore.js', 'ACH_DELAY_CHOICES'),
  },
};

let failed = 0;
Object.entries(files).forEach(([name, value]) => {
  const file = path.join(root, 'rust', 'app', name);
  const wanted = JSON.stringify(value, null, 2) + '\n';
  if (process.argv.includes('--write')) fs.writeFileSync(file, wanted);
  const same = fs.readFileSync(file, 'utf8').replace(/\r\n/g, '\n') === wanted;
  if (!same) failed++;
  console.log((same ? 'PASS ' : 'FAIL ') + 'the Rust version has the same ' + name);
});
process.exit(failed ? 1 : 0);
