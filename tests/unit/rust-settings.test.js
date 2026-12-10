// The Rust version has the same settings: rust/app/settings-defaults.json holds the values of src/core/settingsDefaults.js. After a change there, write it
// again: node tests/unit/rust-settings.test.js --write. Run with `npm test` (tests/run.js).
const fs = require('fs');
const path = require('path');
const file = path.join(__dirname, '..', '..', 'rust', 'app', 'settings-defaults.json');
const wanted = JSON.stringify(require('../../src/core/settingsDefaults'), null, 2) + '\n';
if (process.argv.includes('--write')) fs.writeFileSync(file, wanted);
const same = fs.readFileSync(file, 'utf8').replace(/\r\n/g, '\n') === wanted;
console.log((same ? 'PASS ' : 'FAIL ') + 'the Rust version starts from the same settings');
process.exit(same ? 0 : 1);
