import test from 'node:test';
import assert from 'node:assert/strict';

import {
  catalogFileName,
  cheatFileName,
  cheatSortOrder,
  createInstalledIndex,
  groupCheatEntries,
  installedTupleKey,
  parseCheatSections,
  sectionActionKey,
  sortBuildCheats,
  toCheatName,
} from './cheats.js';

test('parseCheatSections preserves headers and order while trimming section ends', () => {
  const content = [
    'ignored preamble',
    '  [Infinite HP]  ',
    '04000000 00000000',
    '',
    '[Infinite HP]',
    'line with spaces   ',
    '',
  ].join('\n');

  assert.deepEqual(parseCheatSections(content), [
    {
      name: 'Infinite HP',
      content: '  [Infinite HP]  \n04000000 00000000',
    },
    {
      name: 'Infinite HP',
      content: '[Infinite HP]\nline with spaces',
    },
  ]);
  assert.deepEqual(parseCheatSections('no header\njust text'), []);
});

test('toCheatName crops before filtering and supplies a stable empty fallback', () => {
  assert.equal(toCheatName('HP+ Speed! (x2)'), 'HP Speed (x2)');
  assert.equal(toCheatName(`${'A'.repeat(59)}!B`), 'A'.repeat(59));
  assert.equal(cheatFileName('!!!', 'ABCDEF'), 'cheat_ABCDEF');
});

test('groupCheatEntries preserves build order, section provenance, and credits', () => {
  const groups = groupCheatEntries([
    {
      id: 7,
      buildId: 'abc',
      content: '[One]\n1\n[One]\n2',
      credits: 'First API author',
      description: '',
      custom: false,
    },
    {
      id: 8,
      buildId: 'DEF',
      content: '[Other]\n3',
      credits: 'Second build',
      description: '',
      custom: false,
    },
    {
      id: 9,
      buildId: 'AbC',
      content: 'custom without a section',
      credits: 'Ignored custom credit',
      description: '',
      custom: true,
    },
    {
      id: 10,
      buildId: 'ABC',
      content: '[Custom]\n4',
      credits: '',
      description: '',
      custom: true,
    },
  ]);

  assert.deepEqual(groups.map((group) => group.buildId), ['ABC', 'DEF']);
  assert.equal(groups[0].credits, 'First API author');
  assert.deepEqual(groups[0].sections.map((section) => section.name), ['One', 'One', 'Custom']);
  assert.deepEqual(
    groups[0].sections.map(({ entryId, sectionIndex, custom }) => ({ entryId, sectionIndex, custom })),
    [
      { entryId: 7, sectionIndex: 0, custom: false },
      { entryId: 7, sectionIndex: 1, custom: false },
      { entryId: 10, sectionIndex: 0, custom: true },
    ],
  );
  assert.deepEqual(groups[0].customEntries, [
    { entryId: 9, content: 'custom without a section' },
  ]);
});

test('installed and pending keys are collision-safe and normalize only Build ID case', () => {
  assert.notEqual(installedTupleKey('AB_C', 'D'), installedTupleKey('AB', 'C_D'));
  assert.equal(installedTupleKey('abc', 'Exact Name'), installedTupleKey('ABC', 'Exact Name'));
  assert.notEqual(installedTupleKey('ABC', 'Exact Name'), installedTupleKey('ABC', 'exact name'));
  assert.notEqual(sectionActionKey(1, 23), sectionActionKey(12, 3));

  const index = createInstalledIndex([{ buildId: 'abc', cheatName: 'Exact Name' }]);
  assert.equal(index.has(installedTupleKey('ABC', 'Exact Name')), true);
  assert.equal(index.has(installedTupleKey('ABC', 'exact name')), false);
});

test('build sorting preserves row identity and orders names across all sources', () => {
  const [group] = groupCheatEntries([
    { id: 1, buildId: 'ABC', content: '[Speed 10]\n1\n[HP]\n2', credits: '', description: '', custom: false },
    { id: 2, buildId: 'ABC', content: '[hp]\n3\n[Armor]\n4', credits: '', description: '', custom: true },
  ]);
  const [speed, hp, customHp, armor] = group.sections;
  const shared = { titleId: 'game', buildId: 'ABC', name: 'speed 2', code: '5', masterCode: null,
    entryId: 'entry', revisionId: 'revision' };
  assert.deepEqual(sortBuildCheats(group.sections, [shared], 'custom'), [customHp, armor, speed, hp, shared]);
  assert.deepEqual(sortBuildCheats(group.sections, [shared], 'community'), [shared, speed, hp, customHp, armor]);
  assert.deepEqual(sortBuildCheats(group.sections, [shared], 'name'), [armor, hp, customHp, shared, speed]);
  assert.deepEqual(group.sections, [speed, hp, customHp, armor]);
  assert.deepEqual(sortBuildCheats([], [shared], 'custom'), [shared]);
});

test('missing and unknown sort preferences default to custom first', () => {
  assert.equal(cheatSortOrder(null), 'custom');
  assert.equal(cheatSortOrder('unknown'), 'custom');
  assert.equal(cheatSortOrder('community'), 'community');
  assert.equal(cheatSortOrder('name'), 'name');
});

test('packs stay one installable row and only legacy multi-section entries need a separate delete action', () => {
  const content = '{Master Code}\n20000000\n[One]\n1\n[Two]\n2';
  const base = {buildId:'abc', content, credits:'', description:'', custom:true};
  const [group] = groupCheatEntries([
    {...base, id:1, packName:'Speed + HP'},
    {...base, id:2},
    {...base, id:3, content:'[Single]\n1'},
  ]);
  assert.equal(group.sections.length,4);
  const [pack, one, two, single] = group.sections;
  assert.equal(catalogFileName(pack, group.buildId), 'Speed + HP');
  assert.equal(pack.content, content);
  assert.deepEqual(pack.packMembers, ['One','Two']);
  assert.deepEqual([pack,one,two,single].map(item => item.singleEntry), [true,false,false,true]);
  assert.deepEqual(group.customEntries,[{entryId:2,content}]);
});
