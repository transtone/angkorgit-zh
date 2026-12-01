import { describe, expect, it } from 'vitest';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { layoutGraph, type CommitInfo } from '@angkorgit/core';
import { CommitRow } from '../../apps/desktop/src/features/graph/GraphRow';
import { timeAgo } from '../../apps/desktop/src/shared/utils';

const day = 86400;
const now = Math.floor(Date.now() / 1000);

// rebase 之后作者的撰写时间与提交进历史的时间会差很多，行内时间必须跟排序键同源。
const commit: CommitInfo = {
  oid: 'b'.repeat(40), shortOid: 'bbbbbbb', parents: [], summary: 'commit', body: '',
  author: { name: 'A', email: 'a@example.com', time: now - 400 * day },
  committer: { name: 'C', email: 'c@example.com', time: now - 10 * day - 3600 },
  refs: [], isHead: false,
};

const html = renderToStaticMarkup(createElement(CommitRow, {
  commit, row: layoutGraph([commit]).rows[0], gutterWidth: 40, selected: false,
  columns: { refs: true, message: true, author: true, sha: true, date: true },
  onSelect() {}, onContextMenu() {}, onCheckoutRef() {}, onRefMenu() {}, onResetToRemote() {},
}));

describe('graph row date', () => {
  it('shows the committer time, matching the commit-date sort', () => {
    expect(timeAgo(commit.committer.time)).toBe('10 天前');
    expect(html).toContain(timeAgo(commit.committer.time));
    expect(html).not.toContain(timeAgo(commit.author.time));
  });
});
