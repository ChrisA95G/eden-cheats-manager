import test from 'node:test';
import assert from 'node:assert/strict';
import { cheatFileIds, importConflicts, readCheatFile } from './cheat-import.js';

const titleId = '01007300020FA000';
const buildId = '4B159F0F7A360669';
const other = 'ABCDEF0123456789';
const game = { baseTitleId: titleId, baseName:'Game', baseImage:'', baseInstalled:false, baseGame:null, updates:[], dlcs:[] };
const clear = { game:false, version:false, file:false };

test('unknown filenames and names in cheat sections never imply a different game', () => {
  const ids = cheatFileIds('A collection 2026.txt', '[TID 0100123400000000]\n04000000 00000000 00000002');
  assert.deepEqual(ids, {titleId:'', buildId:''});
  assert.deepEqual(importConflicts(ids, game, buildId, buildId), clear);
  assert.deepEqual(importConflicts(ids, game, '', other), clear);
  assert.deepEqual(cheatFileIds('0123456789abcdef01234567.txt',''), ids);
});

test('recognizes conventional filenames, metadata and base or update IDs without guessing from a Build ID', () => {
  const ids = cheatFileIds(buildId.toLowerCase()+'.TXT','');
  assert.deepEqual(ids, {titleId:'',buildId});
  assert.deepEqual(importConflicts(ids,game,other,buildId), {...clear,version:true});
  assert.deepEqual(importConflicts(ids,game,other,other), {...clear,file:true});
  assert.deepEqual(cheatFileIds('Game ['+titleId+']['+buildId+'].txt',''), {titleId,buildId});
  assert.deepEqual(cheatFileIds('TID_'+titleId+'_BID_'+buildId+'.txt',''), {titleId,buildId});
  const update = cheatFileIds('cheats.txt','# Title ID: 01007300020fa800\n// Build ID = '+buildId+'\n[Speed]');
  assert.equal(update.titleId, '01007300020FA800');
  assert.equal(update.buildId, buildId);
  assert.deepEqual(importConflicts(update,game,buildId,buildId), clear);
  const mismatch = cheatFileIds('cheats.txt','TID: 0100000000000000\nBID: '+buildId);
  assert.deepEqual(importConflicts(mismatch,game,buildId,buildId), {...clear,game:true});
});

test('reads text files with BOMs and Windows newlines and rejects bad inputs before preview', async () => {
  assert.equal(await readCheatFile(new File(['\uFEFF[A]\r\n[B]\r'], 'codes.TXT')), '[A]\n[B]\n');
  await assert.rejects(readCheatFile(new File(['no'], 'codes.zip')), /\.txt/);
  await assert.rejects(readCheatFile(new File([new Uint8Array([255])], 'codes.txt')), /UTF-8/);
  await assert.rejects(readCheatFile(new File([new Uint8Array(4194305)], 'big.txt')), /4 MB/);
});

test('only an exact unambiguous library name identifies a game without a Title ID', () => {
  const otherGame = {...game, baseName:'Other game', baseTitleId:'0100000000000000'};
  const games = [game,otherGame];
  const ids = cheatFileIds('OTHER GAME.txt','',games);
  assert.equal(ids.titleId, otherGame.baseTitleId);
  assert.equal(importConflicts(ids,game,buildId,buildId).game,true);
  assert.equal(cheatFileIds('Other game options.txt','',games).titleId,'');
  assert.equal(cheatFileIds('Other game.txt','',[...games,{...game,baseName:'Other game'}]).titleId,'');
  assert.equal(cheatFileIds('Other game.txt','TID: '+titleId,games).titleId,titleId);
});
