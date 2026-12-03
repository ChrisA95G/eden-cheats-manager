import { test } from 'node:test';
import assert from 'node:assert/strict';
import { normalizeCode, installText } from './community-format.js';

const section = {titleId:'0100000000000000',buildId:'0000abcdef123456',name:'Focus',code:'[Focus]\r\n04000000  00000000  0000000a',masterCode:null};

test('preview agrees with the canonical standalone and master-dependent files', () => {
  const ordinary = normalizeCode(section);
  assert.equal(ordinary.buildId,'0000ABCDEF123456');
  assert.equal(installText(ordinary),'[Focus]\n04000000 00000000 0000000A');
  const dependent = normalizeCode({...section,masterCode:'{Setup}\n04000000 00000004 00000001'});
  assert.equal(installText(dependent),'{Master Code}\n04000000 00000004 00000001\n\n'+installText(ordinary));
});

test('each field accepts one complete block and rejects additional named or master sections', () => {
  for (const suffix of ['\n[Second]\n04000000 00000000 00000001','\n{Extra}\n04000000 00000000 00000001']) {
    assert.throws(()=>normalizeCode({...section,code:section.code+suffix}));
  }
  for (const masterCode of ['', '{Setup}', '[Regular]\n04000000 00000004 00000001']) {
    assert.throws(()=>normalizeCode({...section,masterCode}));
  }
});

test('preserves instruction boundaries, checks widths and balances conditional and loop blocks', () => {
  const code='80000001\n30010000 00000001\n08000000 00000000 00000000 00000001\n31010000\n20000000';
  assert.equal(normalizeCode({...section,code}).code,code);
  for (const invalid of ['B0000000','08000000 00000000 00000000','80000001','31010000','21000000','04000000 00000000 00000001\n'+code.replace('31010000','31020000')]) {
    assert.throws(()=>normalizeCode({...section,code:invalid}));
  }
});
