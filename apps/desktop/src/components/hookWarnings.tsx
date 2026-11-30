import { useEffect } from 'react';
import { create } from 'zustand';
import { toast } from 'sonner';
import type { HookWarningEvent } from '@angkorgit/core';
import { listen, type PostHookProgress } from '@/core/ipc';
import { basename } from '@/shared/utils';
import { HookWarningDialog } from './HookFailedDialog';

const useHookWarnings = create<{ open: HookWarningEvent | null }>(() => ({ open: null }));

const AFTER_OPERATION_TOAST_MS = 600;

export function reportHookWarning(warning: HookWarningEvent): void {
  window.setTimeout(() => showHookWarning(warning), AFTER_OPERATION_TOAST_MS);
}

function showHookWarning(warning: HookWarningEvent): void {
  const repoName = basename(warning.repoPath);
  if (warning.status === null && !warning.timedOut) {
    toast.warning(`${warning.hook} 钩子未运行`, { description: warning.message, duration: 12000 });
    return;
  }
  toast.warning(warning.timedOut ? `${warning.hook} 钩子超时` : warning.message, {
    description: warning.timedOut
      ? `${warning.message} ${repoName} 中未撤销任何更改。`
      : `${repoName} 中未撤销任何更改。`,
    duration: 12000,
    action: warning.output || warning.timedOut
      ? { label: warning.output ? '查看输出' : '查看详情', onClick: () => useHookWarnings.setState({ open: warning }) }
      : undefined,
  });
}

function showPostHookProgress({ repoPath, hook, running }: PostHookProgress): void {
  const id = `post-hook:${repoPath}:${hook}`;
  if (running) {
    toast.loading(`正在运行 ${hook}…`, { id, description: basename(repoPath), closeButton: false });
  } else {
    toast.dismiss(id);
  }
}

export function HookWarningHost() {
  const open = useHookWarnings((s) => s.open);
  useEffect(() => {
    let cancelled = false;
    const unlisten: Array<() => void> = [];
    for (const listener of [
      listen('hook-warning', (payload) => reportHookWarning(payload as HookWarningEvent)),
      listen('post-hook-progress', (payload) => showPostHookProgress(payload as PostHookProgress)),
    ]) {
      void listener.then((stop) => {
        if (cancelled) stop();
        else unlisten.push(stop);
      });
    }
    return () => {
      cancelled = true;
      unlisten.forEach((stop) => stop());
    };
  }, []);
  return (
    <HookWarningDialog
      warning={
        open
          ? { hook: open.hook, timedOut: open.timedOut, message: open.message, output: open.output, repoName: basename(open.repoPath) }
          : null
      }
      onClose={() => useHookWarnings.setState({ open: null })}
    />
  );
}
