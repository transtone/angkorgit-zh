import { useMemo } from 'react';
import { toast } from 'sonner';
import { Copy, ShieldOff } from 'lucide-react';
import { cleanCliOutput } from '@angkorgit/core';
import {
  Button,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@angkorgit/design-system';

export type HookOperation = 'commit' | 'amend' | 'push';

export interface HookFailureView {
  operation: HookOperation;
  message: string;
  output: string;
}

export interface HookWarningView {
  hook: string;
  timedOut: boolean;
  message: string;
  output: string;
  repoName: string;
}

const COPY: Record<HookOperation, { outcome: string; retry: string }> = {
  commit: {
    outcome: '未创建任何提交。提交消息仍保留在提交框中。',
    retry: '跳过钩子提交',
  },
  amend: {
    outcome: '上一次提交未被修改。提交消息仍保留在提交框中。',
    retry: '跳过钩子修订',
  },
  push: {
    outcome: '未推送任何内容。',
    retry: '跳过钩子推送',
  },
};

function HookOutput({ output }: { output: string }) {
  return output ? (
    <pre
      data-hook-output
      className="max-h-[50vh] overflow-auto whitespace-pre-wrap rounded-md border border-border bg-surface px-3 py-2 font-mono text-[11px] leading-relaxed text-foreground [overflow-wrap:anywhere]"
    >
      {output}
    </pre>
  ) : (
    <p className="text-xs text-muted">The hook printed nothing.</p>
  );
}

function CopyOutputButton({ output }: { output: string }) {
  const copy = () => {
    void navigator.clipboard.writeText(output).then(
      () => toast.success('Copied the hook output'),
      () => toast.error('Could not copy the hook output'),
    );
  };
  return (
    <Button variant="ghost" onClick={copy} disabled={!output}>
      <Copy /> Copy output
    </Button>
  );
}

export function HookFailedDialog({
  failure,
  onRetry,
  onClose,
}: {
  failure: HookFailureView | null;
  onRetry: () => void;
  onClose: () => void;
}) {
  const output = useMemo(() => cleanCliOutput(failure?.output ?? ''), [failure?.output]);
  const text = COPY[failure?.operation ?? 'commit'];
  return (
    <Dialog open={failure !== null} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="max-w-2xl" data-hook-failed={failure?.operation}>
        <DialogHeader>
          <DialogTitle>钩子阻止了{failure?.operation === 'amend' ? '修订' : failure?.operation === 'push' ? '推送' : '提交'}</DialogTitle>
          <DialogDescription>
            {failure?.message} {text.outcome}
          </DialogDescription>
        </DialogHeader>
        <HookOutput output={output} />
        <DialogFooter className="flex-wrap justify-between" data-hook-actions>
          <CopyOutputButton output={output} />
          <div className="flex flex-wrap justify-end gap-2">
            <Button variant="outline" onClick={onRetry}>
              <ShieldOff /> {text.retry}
            </Button>
            <Button onClick={onClose} autoFocus>
              关闭
            </Button>
          </div>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function HookWarningDialog({ warning, onClose }: { warning: HookWarningView | null; onClose: () => void }) {
  const output = useMemo(() => cleanCliOutput(warning?.output ?? ''), [warning?.output]);
  return (
    <Dialog open={warning !== null} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="max-w-2xl" data-hook-warning={warning?.hook}>
        <DialogHeader>
          <DialogTitle>
            The {warning?.hook ?? 'post-checkout'} hook {warning?.timedOut ? 'timed out' : 'failed'}
          </DialogTitle>
          <DialogDescription>
            {warning?.message} Nothing was undone in {warning?.repoName}
            {warning?.timedOut ? '.' : ': git ignores the exit code of this hook.'}
          </DialogDescription>
        </DialogHeader>
        <HookOutput output={output} />
        <DialogFooter className="flex-wrap justify-between" data-hook-actions>
          <CopyOutputButton output={output} />
          <Button onClick={onClose} autoFocus>
            Close
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
