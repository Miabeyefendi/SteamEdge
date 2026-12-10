// The layout checks in another interface language, at the sizes where longer words run out of room first.
process.env.LANGX = 'es';
process.env.SIZES = '[[900,560],[1000,540],[700,900],[640,900],[480,800]]';
require('./ui-layout.test.js');
