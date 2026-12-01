import { memo, useLayoutEffect, useRef, useState } from 'react';
import type { GraphRow as GraphRowData, RefInfo } from '@angkorgit/core';
import { Badge, HoverCard, HoverCardContent, HoverCardTrigger, cn } from '@angkorgit/design-system';
import { Archive, Check, Cloud, CloudOff, GitMerge, Monitor, Tag as TagIcon, FolderTree } from 'lucide-react';
import type { CommitInfo } from '@angkorgit/core';
import { Avatar } from '@/components/Avatar';
import { toast } from 'sonner';
import { formatDate, timeAgo } from '@/shared/utils';
import { DEFAULT_GRAPH_COLUMNS, type GraphColumns } from '@/features/ui/store';

export const ROW_HEIGHT = 32;
export const REF_COL_WIDTH = 150;
export const GUTTER_GAP = 10;
export const AUTHOR_COL_WIDTH = 112;
const OVERFLOW_BADGE_WIDTH = 34;
const CHAR_WIDTH = 6.4;
const CHIP_PADDING = 18;
const CHIP_ICON = 14;
export const LANE_WIDTH = 22;
export const GUTTER_DEFAULT_WIDTH = 190;
export const GUTTER_MIN_WIDTH = 60;
export const GUTTER_MAX_WIDTH = 600;
export const GUTTER_BASE = 18;
const NODE_RADIUS = 4;
const AVATAR_SIZE = 20;
const TAIL_HEIGHT = 22;
const TAIL_EDGE = 2;
const NODE_RING = 2;
const NODE_HALO = 1.5;

export function laneColor(color: number): string {
  return `hsl(var(--graph-${color % 10}))`;
}

const laneTint = (color: number, alpha: number) => `hsl(var(--graph-${color % 10}) / ${alpha})`;

export const laneX = (lane: number, laneWidth: number = LANE_WIDTH) =>
  AVATAR_SIZE / 2 + NODE_RING + NODE_HALO + 1 + lane * laneWidth;

export function GraphTailDefs() {
  return (
    <svg width={0} height={0} className="absolute" aria-hidden>
      <defs>
        {Array.from({ length: 10 }, (_, i) => (
          <linearGradient key={i} id={`graph-tail-${i}`} x1="0" x2="1" y1="0" y2="0">
            <stop offset="0" stopColor={laneColor(i)} style={{ stopOpacity: 'var(--graph-tail-start)' }} />
            <stop offset="0.55" stopColor={laneColor(i)} style={{ stopOpacity: 'var(--graph-tail-mid)' }} />
            <stop offset="1" stopColor={laneColor(i)} style={{ stopOpacity: 'var(--graph-tail-end)' }} />
          </linearGradient>
        ))}
      </defs>
    </svg>
  );
}

export function gutterWidthFor(maxLane: number, laneWidth: number = LANE_WIDTH, limit: number = GUTTER_DEFAULT_WIDTH): number {
  return Math.min(GUTTER_BASE + (maxLane + 1) * laneWidth, limit);
}

export function gutterOverflowFor(maxLane: number, laneWidth: number = LANE_WIDTH, limit: number = GUTTER_DEFAULT_WIDTH): number {
  return Math.max(0, GUTTER_BASE + (maxLane + 1) * laneWidth - gutterWidthFor(maxLane, laneWidth, limit));
}

export const clampGraphWidth = (width: number) => Math.round(Math.min(GUTTER_MAX_WIDTH, Math.max(GUTTER_MIN_WIDTH, width)));

export const GRAPH_LANES_SELECTOR = '[data-graph-lanes]';
export const GRAPH_NODE_SELECTOR = '[data-graph-node]';
const NODE_REACH = AVATAR_SIZE / 2 + NODE_RING + NODE_HALO;
const MERGE_DOT_SIZE = 2 * NODE_RADIUS + 1;

export function stickyNodeShift(x: number, min: number, max: number, offset: number): number {
  return Math.min(Math.max(x - offset, min), Math.max(min, max)) - x;
}
export const GRAPH_SCROLL_ATTR = 'data-graph-scroll-x';
const CY = ROW_HEIGHT / 2;
const RAIL_RADIUS = 6;

function railIn(from: number, to: number): string {
  if (from === to) return `M ${from} 0 V ${CY}`;
  const r = Math.min(RAIL_RADIUS, Math.abs(to - from));
  const s = to > from ? 1 : -1;
  return `M ${from} 0 V ${CY - r} Q ${from} ${CY} ${from + s * r} ${CY} H ${to}`;
}

function railOut(from: number, to: number): string {
  if (from === to) return `M ${from} ${CY} V ${ROW_HEIGHT}`;
  const r = Math.min(RAIL_RADIUS, Math.abs(to - from));
  const s = to > from ? 1 : -1;
  return `M ${from} ${CY} H ${to - s * r} Q ${to} ${CY} ${to} ${CY + r} V ${ROW_HEIGHT}`;
}

function StashNode({ color }: { color?: number }) {
  return (
    <span
      role="img"
      aria-label="暂存"
      className="flex items-center justify-center"
      style={{
        width: AVATAR_SIZE,
        height: AVATAR_SIZE,
        color: color === undefined ? 'hsl(var(--muted-foreground))' : laneColor(color),
      }}
    >
      <Archive className="size-3" />
    </span>
  );
}


function GraphGutter({
  row,
  width,
  laneWidth,
  author,
  oid,
  hasRefs,
  isStash,
  showTail,
  overflow,
}: {
  row: GraphRowData;
  width: number;
  laneWidth: number;
  author: CommitInfo['author'];
  oid: string;
  hasRefs: boolean;
  isStash: boolean;
  showTail: boolean;
  overflow: number;
}) {
  const { node, passing } = row;
  const x = (lane: number) => laneX(lane, laneWidth);
  const nx = x(node.lane);
  const total = width + GUTTER_GAP;
  const layerWidth = total + 2 * overflow;
  const nodeData = {
    'data-graph-node': '',
    'data-node-x': nx,
    'data-node-min': NODE_REACH + 1,
    'data-node-max': total - TAIL_EDGE - 1 - NODE_REACH,
  };
  return (
    <div className="relative shrink-0 overflow-hidden" style={{ width: total, height: ROW_HEIGHT }}>
      <div
        data-graph-lanes
        className="absolute top-0"
        style={{ left: -overflow, width: layerWidth, height: ROW_HEIGHT, willChange: overflow > 0 ? 'transform' : undefined }}
      >
      <svg width={layerWidth} height={ROW_HEIGHT} className="block" aria-hidden>
        <g transform={overflow > 0 ? `translate(${overflow} 0)` : undefined}>
        {showTail && (
          <rect
            data-graph-tail
            x={nx}
            y={CY - TAIL_HEIGHT / 2}
            width={Math.max(0, total - nx + overflow)}
            height={TAIL_HEIGHT}
            fill={`url(#graph-tail-${node.color % 10})`}
          />
        )}
        {hasRefs && (
          <line
            data-graph-connector
            x1={-overflow}
            y1={CY}
            x2={nx}
            y2={CY}
            stroke={laneColor(node.color)}
            strokeOpacity={0.85}
            strokeWidth={1.5}
          />
        )}
        {passing.map((p) => (
          <line
            key={`p${p.lane}`}
            x1={x(p.lane)}
            y1={0}
            x2={x(p.lane)}
            y2={ROW_HEIGHT}
            stroke={laneColor(p.color)}
            strokeWidth={2}
          />
        ))}
        {node.closing.map((c) => (
          <path
            key={`c${c.lane}`}
            d={railIn(x(c.lane), nx)}
            stroke={laneColor(c.color)}
            strokeWidth={2}
            fill="none"
          />
        ))}
        {node.merges.map((m) => (
          <path
            key={`m${m.lane}`}
            d={railOut(nx, x(m.lane))}
            stroke={laneColor(m.color)}
            strokeWidth={2}
            fill="none"
          />
        ))}
        {node.hasIncoming && (
          <line x1={nx} y1={0} x2={nx} y2={CY} stroke={laneColor(node.color)} strokeWidth={2} />
        )}
        {node.continues && (
          <line x1={nx} y1={CY} x2={nx} y2={ROW_HEIGHT} stroke={laneColor(node.color)} strokeWidth={2} />
        )}
        </g>
      </svg>
      </div>
      {hasRefs && overflow > 0 && (
        <span
          className="absolute"
          style={{ left: 0, top: CY - 0.75, width: NODE_REACH + 1, height: 1.5, background: laneColor(node.color), opacity: 0.85 }}
        />
      )}
      {showTail && (
        <span
          data-graph-tail-edge
          className="absolute"
          style={{ left: total - TAIL_EDGE, top: 2, width: TAIL_EDGE, height: ROW_HEIGHT - 4, background: laneColor(node.color) }}
        />
      )}
      {node.isMerge ? (
        <span
          {...nodeData}
          className="absolute rounded-full"
          style={{
            left: nx - MERGE_DOT_SIZE / 2,
            top: CY - MERGE_DOT_SIZE / 2,
            width: MERGE_DOT_SIZE,
            height: MERGE_DOT_SIZE,
            border: `2px solid ${laneColor(node.color)}`,
            background: 'hsl(var(--surface))',
            willChange: overflow > 0 ? 'transform' : undefined,
          }}
        />
      ) : (
        <span
          {...nodeData}
          className="absolute overflow-hidden rounded-full"
          title={isStash ? '暂存' : author.name}
          style={{
            left: nx - AVATAR_SIZE / 2,
            top: CY - AVATAR_SIZE / 2,
            width: AVATAR_SIZE,
            height: AVATAR_SIZE,
            boxShadow: `0 0 0 ${NODE_HALO}px hsl(var(--background)), 0 0 0 ${NODE_HALO + NODE_RING}px ${laneColor(node.color)}`,
            background: 'hsl(var(--surface))',
            outline: isStash ? `1.5px dashed ${laneColor(node.color)}` : undefined,
            outlineOffset: isStash ? -1.5 : undefined,
            willChange: overflow > 0 ? 'transform' : undefined,
          }}
        >
          {isStash ? <StashNode color={node.color} /> : <Avatar name={author.name} email={author.email} oid={oid} size={AVATAR_SIZE} />}
        </span>
      )}
    </div>
  );
}

export interface RefGroup {
  label: string;
  primary: RefInfo;
  local: boolean;
  remote: boolean;
  tag: boolean;
  detachedHead: boolean;
  stash?: boolean;
  stale?: boolean;
  remoteNames?: string[];
  tagLocal?: boolean;
  tagRemotes?: string[];
}

const groupRank = (g: RefGroup, headBranch: string | null) =>
  g.detachedHead ? 0 : g.local ? (g.label === headBranch ? 1 : 2) : g.remote ? 3 : g.stash ? 5 : 4;

export function groupRefs(refs: RefInfo[], headBranch: string | null = null, staleRemoteRefs?: ReadonlySet<string>, hideRemotePrefix = false): RefGroup[] {
  const out: RefGroup[] = [];
  const index = new Map<string, number>();
  const tags = new Map<string, RefGroup>();
  const hasLocal = refs.some((r) => r.kind === 'localBranch');
  for (const ref of [...refs].sort((a, b) => Number(b.kind === 'localBranch') - Number(a.kind === 'localBranch'))) {
    if (ref.kind === 'head') {
      if (!hasLocal) {
        out.push({ label: 'HEAD', primary: ref, local: false, remote: false, tag: false, detachedHead: true });
      }
    } else if (ref.kind === 'localBranch') {
      const i = index.get(ref.shorthand);
      if (i !== undefined) {
        out[i].local = true;
        out[i].primary = ref;
      } else {
        index.set(ref.shorthand, out.length);
        out.push({ label: ref.shorthand, primary: ref, local: true, remote: false, tag: false, detachedHead: false });
      }
    } else if (ref.kind === 'remoteBranch') {
      const base = ref.shorthand.split('/').slice(1).join('/') || ref.shorthand;
      const stale = staleRemoteRefs?.has(ref.name) ?? false;
      // Only a live remote ref may share a chip with a local branch.
      const local = out.find((group) => group.local && group.label === base);
      if (local && !stale) {
        local.remote = true;
        (local.remoteNames ??= []).push(ref.shorthand);
      } else {
        // 只有一个远端时，远端分支不再带 origin/ 前缀；云图标与悬停提示仍给出完整引用。
        out.push({ label: hideRemotePrefix && !stale ? base : ref.shorthand, primary: ref, local: false, remote: true, tag: false, detachedHead: false, stale });
      }
    } else if (ref.kind === 'stash') {
      out.push({ label: ref.shorthand, primary: ref, local: false, remote: false, tag: false, detachedHead: false, stash: true });
    } else if (ref.kind === 'tag' || ref.kind === 'remoteTag') {
      let group = tags.get(ref.shorthand);
      if (!group) {
        group = { label: ref.shorthand, primary: ref, local: false, remote: false, tag: true,
          detachedHead: false, tagLocal: false, tagRemotes: [] };
        tags.set(ref.shorthand, group);
        out.push(group);
      }
      if (ref.kind === 'tag') {
        group.tagLocal = true;
        group.primary = ref;
      } else if (ref.remote && !group.tagRemotes!.includes(ref.remote)) {
        group.tagRemotes!.push(ref.remote);
      }
    }
  }
  for (const group of tags.values()) group.tagRemotes!.sort();
  return out.sort((a, b) => groupRank(a, headBranch) - groupRank(b, headBranch));
}

export function estimateChipWidth(group: RefGroup, head: boolean): number {
  const icons = (group.local ? 1 : 0) + (group.remote ? 1 : 0) + (group.tag ? 1 : 0) + (group.stash ? 1 : 0) + (head || group.detachedHead ? 1 : 0);
  return Math.round(group.label.length * CHAR_WIDTH + CHIP_PADDING + (icons + (group.tagRemotes?.length ? 1 : 0)) * CHIP_ICON);
}

function fitGroups(groups: RefGroup[], available: number, isHead: boolean): RefGroup[] {
  if (groups.length <= 1) return groups;
  const shown: RefGroup[] = [];
  let used = 0;
  for (let i = 0; i < groups.length; i += 1) {
    const width = estimateChipWidth(groups[i], isHead && shown.length === 0 && groups[i].local);
    const remainingAfter = groups.length - (i + 1);
    const reserve = remainingAfter > 0 ? OVERFLOW_BADGE_WIDTH : 0;
    if (shown.length > 0 && used + 4 + width + reserve > available) break;
    shown.push(groups[i]);
    used += (shown.length > 1 ? 4 : 0) + width;
  }
  return shown;
}



function RefChip({
  group,
  head,
  worktree,
  separated,
  color,
  onCheckoutRef,
  onRefMenu,
  onResetToRemote,
  showTitle = true,
  overlay = false,
  active = false,
  menuOpen = false,
  refName,
}: {
  group: RefGroup;
  head: boolean;
  worktree?: string;
  separated: boolean;
  showTitle?: boolean;
  overlay?: boolean;
  active?: boolean;
  menuOpen?: boolean;
  refName?: string;
  color: number;
  onCheckoutRef: (ref: RefInfo) => void;
  onRefMenu: (event: React.MouseEvent, ref: RefInfo) => void;
  onResetToRemote: (ref: RefInfo) => void;
}) {
  const [hovered, setHovered] = useState(false);
  const emphasized = !head && !group.stale && !group.stash && (active || (!menuOpen && hovered));
  const tint = emphasized ? 0.24 : 0.16;
  const tagSources = [...(group.tagLocal ? ['本地'] : []), ...(group.tagRemotes ?? [])].join('、');
  const laneStyle = group.stale
    ? { background: 'hsl(var(--muted) / 0.25)', borderColor: 'hsl(var(--muted-foreground) / 0.35)', color: 'hsl(var(--muted-foreground))' }
    : group.stash
    ? undefined
    : head
      ? { background: laneColor(color), borderColor: laneColor(color), color: 'hsl(var(--background))' }
      : { background: laneTint(color, tint), borderColor: laneTint(color, emphasized ? 0.65 : 0.45),
          color: emphasized ? `color-mix(in srgb, ${laneColor(color)} 88%, hsl(var(--foreground)))` : laneColor(color) };
  const chipStyle = overlay && !head
    ? { ...laneStyle, background: group.stale
      ? 'color-mix(in srgb, hsl(var(--muted)) 25%, hsl(var(--surface-overlay)))'
      : group.stash ? 'hsl(var(--surface-raised))'
      : `color-mix(in srgb, ${laneColor(color)} ${tint * 100}%, hsl(var(--surface-overlay)))` }
    : laneStyle;
  return (
    <Badge
      tone="neutral"
      data-ref-name={refName}
      data-ref-interactive
      data-tag-sources={group.tag ? tagSources : undefined}
      data-stale-remote-ref={group.stale ? group.primary.name : undefined}
      data-lane-chip={group.stash || group.stale ? undefined : color % 10}
      style={chipStyle}
      onPointerEnter={() => setHovered(true)}
      onPointerLeave={() => setHovered(false)}
      className={cn(
        'min-w-0 max-w-full shrink whitespace-nowrap transition-colors duration-[120ms]',
        !group.tag && !group.stash && !head && 'cursor-pointer',
        group.stale && 'border-dashed',
        group.stash && 'max-w-[11rem] cursor-pointer border-dashed hover:!bg-surface-overlay',
        head && 'cursor-pointer shadow-soft',
      )}
      title={!showTitle ? undefined :
        group.stale
          ? `${group.primary.shorthand} · 过期的远程跟踪分支\n上次检查时远端分支已删除；右键可删除远程跟踪引用，不影响本地分支或远端仓库。`
          : group.stash
          ? `${group.label}\n暂存——单击此行查看文件，右键应用、弹出或丢弃`
          : group.tag || group.detachedHead
          ? group.detachedHead
            ? 'HEAD 游离在该提交处'
            : `${group.label} · ${tagSources}`
          : separated
            ? `${group.primary.shorthand}——双击将 ${group.primary.shorthand.split('/').slice(1).join('/')} 重置到此处，右键显示操作`
            : `${group.label}${group.local ? ' · 本地' : ''}${group.remote ? ` · ${group.remoteNames?.join('、') ?? group.primary.shorthand}` : ''}${worktree ? ` · 位于工作树 ${worktree}` : ''}——${worktree ? '双击切换到该工作树' : group.local ? '双击检出' : `双击从此处检出 ${group.primary.shorthand.split('/').slice(1).join('/')}（本地分支落后时会快进）`}，右键显示操作`
      }
      onDoubleClick={(e) => {
        if (group.tag || group.detachedHead || group.stash) return;
        e.stopPropagation();
        if (separated) onResetToRemote(group.primary);
        else onCheckoutRef(group.primary);
      }}
      onContextMenu={(e) => {
        if (group.detachedHead) return;
        e.preventDefault();
        e.stopPropagation();
        onRefMenu(e, group.primary);
      }}
    >
      {head && <Check className="size-2.5 shrink-0" />}
      {group.tag && <TagIcon className="size-2.5 shrink-0" />}
      {group.stash && <Archive className="size-2.5 shrink-0" />}
      <span className="truncate">{group.label}</span>
      {group.local && !worktree && <Monitor className="size-2.5 shrink-0" />}
      {worktree && <FolderTree className="size-2.5 shrink-0" />}
      {group.remote && (group.stale ? <CloudOff className="size-2.5 shrink-0" /> : <Cloud className="size-2.5 shrink-0" />)}
      {!!group.tagRemotes?.length && <Cloud className="size-2.5 shrink-0" />}
    </Badge>
  );
}

const stopRowGestures = {
  onClick: (e: React.MouseEvent) => e.stopPropagation(),
  onDoubleClick: (e: React.MouseEvent) => e.stopPropagation(),
  onContextMenu: (e: React.MouseEvent) => e.stopPropagation(),
};

function RefCell({
  refs,
  isHead,
  color,
  width,
  headBranch = null,
  worktrees,
  resettableBranches,
  staleRemoteRefs,
  hideRemotePrefix = false,
  refMenuOpen = false,
  activeRefName,
  onCloseRefMenu,
  onCheckoutRef,
  onRefMenu,
  onResetToRemote,
}: {
  refs: RefInfo[];
  isHead: boolean;
  headBranch?: string | null;
  color: number;
  width: number;
  worktrees?: ReadonlyMap<string, string>;
  resettableBranches?: ReadonlySet<string>;
  staleRemoteRefs?: ReadonlySet<string>;
  hideRemotePrefix?: boolean;
  refMenuOpen?: boolean;
  activeRefName?: string;
  onCloseRefMenu?: () => void;
  onCheckoutRef: (ref: RefInfo) => void;
  onRefMenu: (event: React.MouseEvent, ref: RefInfo) => void;
  onResetToRemote: (ref: RefInfo) => void;
}) {
  const [more, setMore] = useState(false);
  const panelOpen = more || refMenuOpen;
  const cellRef = useRef<HTMLSpanElement>(null);
  const [panelOffset, setPanelOffset] = useState({ sideOffset: -27, alignOffset: 0 });
  useLayoutEffect(() => {
    if (!panelOpen) return;
    const cell = cellRef.current?.getBoundingClientRect();
    const first = cellRef.current?.querySelector('[data-ref-name]')?.getBoundingClientRect();
    if (cell && first) setPanelOffset({ sideOffset: first.top - cell.bottom, alignOffset: first.left - cell.left });
  }, [panelOpen]);
  const groups = groupRefs(refs, headBranch, staleRemoteRefs, hideRemotePrefix);
  const shown = fitGroups(groups, width - 8, isHead);
  const hidden = groups.slice(shown.length);
  const headOf = (list: RefGroup[]) => {
    let marked = false;
    return list.map((group) => {
      const head =
        group.detachedHead ||
        (isHead && group.local && (headBranch ? group.label === headBranch : !marked));
      if (head) marked = true;
      return head;
    });
  };
  const chip = (group: RefGroup, head: boolean, inOverlay = false) => (
    <RefChip
      key={group.primary.name}
      group={group}
      head={head}
      worktree={group.local ? worktrees?.get(group.label) : undefined}
      color={color}
      separated={!group.stale && group.remote && !group.local && (resettableBranches?.has(group.primary.shorthand.split('/').slice(1).join('/')) ?? false)}
      showTitle={group.tag ? inOverlay || !more : !more && !inOverlay}
      overlay={inOverlay}
      active={activeRefName === group.primary.name}
      menuOpen={refMenuOpen}
      refName={group.primary.name}
      onCheckoutRef={onCheckoutRef}
      onRefMenu={(event, ref) => {
        setMore(false);
        onRefMenu(event, ref);
      }}
      onResetToRemote={onResetToRemote}
    />
  );
  const shownHeads = headOf(shown);
  const cell = (
    <span ref={cellRef} className={cn('-mr-2 flex h-full shrink-0 items-center gap-1', hidden.length > 0 && panelOpen && '[&>[data-ref-name]]:invisible')} style={{ width }}>
      {shown.map((group, i) => chip(group, shownHeads[i]))}
      {hidden.length > 0 && (
        <Badge
          role="note"
          data-ref-overflow
          aria-label={`还有 ${hidden.length} 个引用`}
          className="shrink-0 cursor-default"
          title={more ? undefined : hidden.map((g) => g.label).join(', ')}
        >
          +{hidden.length}
        </Badge>
      )}
      {groups.length > 0 && (
        <span
          className="h-px min-w-1 flex-1"
          style={{ background: laneColor(color), opacity: 0.85, height: 1.5 }}
        />
      )}
    </span>
  );
  if (hidden.length === 0) return cell;
  const allHeads = headOf(groups);
  return (
    <HoverCard open={panelOpen} onOpenChange={(open) => {
      if (refMenuOpen) return;
      setMore(open);
    }} openDelay={200} closeDelay={150}>
      <HoverCardTrigger asChild>{cell}</HoverCardTrigger>
      <HoverCardContent
        side="bottom"
        align="start"
        sideOffset={panelOffset.sideOffset}
        alignOffset={panelOffset.alignOffset}
        avoidCollisions={false}
        data-more-refs
        onEscapeKeyDown={(event) => {
          if (refMenuOpen) {
            event.preventDefault();
            onCloseRefMenu?.();
          }
        }}
        style={{ animation: 'none', background: 'transparent', border: 0, boxShadow: 'none', padding: 0 }}
        className="flex max-h-[min(24rem,70vh)] max-w-[min(32rem,calc(100vw-16px))] flex-col items-start gap-0 overflow-auto"
        {...stopRowGestures}
      >
        {groups.map((group, i) => chip(group, allHeads[i], true))}
      </HoverCardContent>
    </HoverCard>
  );
}

interface Props {
  commit: CommitInfo;
  row: GraphRowData;
  gutterWidth: number;
  selected: boolean;
  contextMenuOpen?: boolean;
  activeRefName?: string;
  laneWidth?: number;
  columns?: GraphColumns;
  showTail?: boolean;
  graphOverflow?: number;
  headBranch?: string | null;
  worktrees?: ReadonlyMap<string, string>;
  resettableBranches?: ReadonlySet<string>;
  staleRemoteRefs?: ReadonlySet<string>;
  hideRemotePrefix?: boolean;
  refMenuOpen?: boolean;
  onCloseRefMenu?: () => void;
  onSelect: (oid: string, event: React.MouseEvent) => void;
  onContextMenu: (event: React.MouseEvent, commit: CommitInfo) => void;
  onCheckoutRef: (ref: RefInfo) => void;
  onRefMenu: (event: React.MouseEvent, ref: RefInfo, commit: CommitInfo) => void;
  onResetToRemote: (ref: RefInfo, commit: CommitInfo) => void;
}

export const CommitRow = memo(function CommitRow({
  commit,
  row,
  gutterWidth,
  selected,
  contextMenuOpen = false,
  laneWidth = LANE_WIDTH,
  columns = DEFAULT_GRAPH_COLUMNS,
  showTail = true,
  graphOverflow = 0,
  headBranch = null,
  worktrees,
  resettableBranches,
  staleRemoteRefs,
  hideRemotePrefix,
  refMenuOpen,
  activeRefName,
  onCloseRefMenu,
  onSelect,
  onContextMenu,
  onCheckoutRef,
  onRefMenu,
  onResetToRemote,
}: Props) {
  const isMergeCommit = commit.parents.length > 1;
  const isStash = commit.refs.some((ref) => ref.kind === 'stash');
  const rowMenuOpen = contextMenuOpen && !refMenuOpen;
  const refCell = columns.refs ? (
    <RefCell
      refs={commit.refs}
      isHead={commit.isHead}
      headBranch={headBranch}
      color={row.node.color}
      width={REF_COL_WIDTH}
      worktrees={worktrees}
      resettableBranches={resettableBranches}
      staleRemoteRefs={staleRemoteRefs}
      hideRemotePrefix={hideRemotePrefix}
      refMenuOpen={refMenuOpen}
      activeRefName={activeRefName}
      onCloseRefMenu={onCloseRefMenu}
      onCheckoutRef={onCheckoutRef}
      onRefMenu={(e, ref) => onRefMenu(e, ref, commit)}
      onResetToRemote={(ref) => onResetToRemote(ref, commit)}
    />
  ) : null;
  return (
    <div
      role="row"
      aria-selected={selected}
      className={cn(
        'flex h-8 cursor-pointer select-none items-center gap-2 pr-4 text-sm transition-colors',
        columns.refs ? 'pl-1' : 'pl-4',
        {
          'bg-primary/10': selected && !rowMenuOpen,
          'bg-surface-raised': rowMenuOpen,
          'bg-transparent': refMenuOpen && !selected,
          'hover:bg-surface-raised [&:has([data-ref-interactive]:hover)]:hover:bg-transparent':
            !selected && !contextMenuOpen && !refMenuOpen,
        },
        commit.isHead && 'font-medium',
      )}
      onClick={(e) => {
        if ((e.target as HTMLElement).closest('[data-ref-overflow]')) return;
        onSelect(commit.oid, e);
      }}
      onContextMenu={(e) => {
        if ((e.target as HTMLElement).closest('[data-ref-overflow]')) {
          e.preventDefault();
          return;
        }
        onContextMenu(e, commit);
      }}
    >
      {refCell}
      <GraphGutter
        row={row}
        width={gutterWidth}
        laneWidth={laneWidth}
        author={commit.author}
        oid={commit.oid}
        hasRefs={columns.refs && commit.refs.length > 0}
        isStash={isStash}
        showTail={showTail}
        overflow={graphOverflow}
      />
      {commit.isHead && commit.refs.length === 0 && <Badge tone="primary">HEAD</Badge>}
      {columns.message ? (
        <>
          {isMergeCommit && <GitMerge className="size-3.5 shrink-0 text-faint" />}
          <span className={cn('min-w-0 flex-1 truncate text-[12px]', isMergeCommit && !selected && 'text-muted')}>
            {commit.summary || <span className="text-faint">（无消息）</span>}
          </span>
        </>
      ) : null}
      {columns.author && (
        <span
          className="shrink-0 truncate text-[11px] text-muted"
          style={{ width: AUTHOR_COL_WIDTH }}
          title={`${commit.author.name} <${commit.author.email}>`}
        >
          {commit.author.name}
        </span>
      )}
      {columns.hash && (
      <button
        type="button"
        className={cn(
          'w-14 shrink-0 rounded px-0.5 font-mono text-[11px] text-faint hover:bg-surface-raised hover:text-foreground',
          columns.message ? 'text-right' : 'text-left',
        )}
        title="复制完整哈希"
        onClick={(e) => {
          e.stopPropagation();
          void navigator.clipboard.writeText(commit.oid);
          toast.success('已复制提交哈希');
        }}
      >
        {commit.shortOid.slice(0, 7)}
      </button>
      )}
      {columns.date && (
      <span
        className={cn(
          'w-[4.5rem] shrink-0 whitespace-nowrap text-[11px] text-faint',
          columns.message ? 'text-right' : 'text-left',
        )}
        title={formatDate(commit.committer.time)}
      >
        {timeAgo(commit.committer.time)}
      </span>
      )}
      {!columns.message && <span className="min-w-0 flex-1" />}
    </div>
  );
});
