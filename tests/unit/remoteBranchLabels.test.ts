import { describe, expect, it } from 'vitest';
import type { RefInfo } from '@angkorgit/core';
import { groupRefs } from '../../apps/desktop/src/features/graph/GraphRow';

const remote = (shorthand: string): RefInfo => ({
  kind: 'remoteBranch', name: `refs/remotes/${shorthand}`, shorthand, remote: shorthand.split('/')[0],
});
const local = (shorthand: string): RefInfo => ({
  kind: 'localBranch', name: `refs/heads/${shorthand}`, shorthand,
});

describe('single remote branch labels', () => {
  it('drops the remote prefix when the repository has one remote', () => {
    const [group] = groupRefs([remote('origin/main')], null, undefined, true);
    expect(group).toMatchObject({ label: 'main', remote: true, local: false });
    expect(group.primary.shorthand).toBe('origin/main');
  });

  it('keeps the prefix with two or more remotes', () => {
    const labels = groupRefs([remote('origin/main'), remote('upstream/main')], null, undefined, false)
      .map((group) => group.label);
    expect(labels.sort()).toEqual(['origin/main', 'upstream/main']);
  });

  it('keeps the prefix on a stale tracking ref', () => {
    const stale = new Set(['refs/remotes/origin/main']);
    const [group] = groupRefs([remote('origin/main')], null, stale, true);
    expect(group).toMatchObject({ label: 'origin/main', stale: true });
  });

  it('still merges a live remote into the same-named local branch', () => {
    const [group] = groupRefs([local('main'), remote('origin/main')], null, undefined, true);
    expect(group).toMatchObject({ label: 'main', local: true, remote: true });
  });
});
