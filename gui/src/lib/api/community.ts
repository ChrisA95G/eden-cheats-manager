import { invoke } from '@tauri-apps/api/core';
import type { SharedCode } from '../domain/community-format.js';
import { TERMS_VERSION } from '../domain/community-format.js';

export type Revision = SharedCode & {entryId:string, revisionId:string, fingerprint?:string};
export type Vote = 'up' | 'down';
export type Rating = {fingerprint:string, up:number, down:number, choice:Vote|null, canVote:boolean};
export type ShareResult = {localRequest:string, outcome:string, status:string, reason:string, receipt?:string, entryId:string, revisionId:string};

export const enabled = () => invoke<boolean>('community_enabled');
export const sync = () => invoke<void>('community_sync');
export const status = () => invoke<{notices:string[],lastSync:number|null}>('community_status');
export const catalog = (titleId:string) => invoke<Revision[]>('community_catalog', {titleId});
export const share = (code:SharedCode, rights:boolean) => invoke<ShareResult>('community_share',
  {code,rights,termsVersion:TERMS_VERSION});
type InstallTarget = {titleId:string,cheatName:string,destination:string,replace:boolean};
export type InstalledFile = Omit<InstallTarget, 'replace'> & {buildId:string};
export const installProvided = (titleId:string, entryId:number, sectionIndex:number, fingerprint:string, target:InstallTarget) =>
  invoke<void>('install_provided',{titleId,entryId,sectionIndex,fingerprint,target});
export const install = (shown:Revision, target:InstallTarget) =>
  invoke<void>('community_install',{shown,target});
export const ratings = (titleId:string) => invoke<Rating[]>('community_ratings', {titleId});
export const vote = (titleId:string, fingerprint:string, choice:Vote|null, installedFile?:InstalledFile) =>
  invoke<Rating>('community_vote', {titleId,fingerprint,choice,installedFile});
export const report = (revisionId:string, category:string, note:string, token:string) =>
  invoke<void>('community_report', {revisionId,category,note,token});
export function requestToken() {
  return [...crypto.getRandomValues(new Uint8Array(32))].map(byte => byte.toString(16).padStart(2,'0')).join('');
}

export const acknowledgeShare = (localRequest:string) => invoke<void>('community_ack_share',{localRequest});
