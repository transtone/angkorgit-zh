import type { HttpClient } from '../../ai/types';
import type { ForgeRemote } from '../remote';
import type { ForgeProvider } from '../provider';
import { createForgeJsonRequest, pullRequestCheckoutSpec, toUnix } from '../shared';
import {
  ForgeError,
  type CreatePullRequestInput,
  type ForgeUser,
  type PullRequestCheckoutSpec,
  type PullRequestInfo,
} from '../types';

interface GithubUser {
  login?: string;
  avatar_url?: string;
}

interface GithubRef {
  ref?: string;
  sha?: string;
  repo?: { full_name?: string } | null;
}

interface GithubPull {
  number: number;
  title?: string;
  html_url?: string;
  state?: string;
  draft?: boolean;
  merged_at?: string | null;
  created_at?: string;
  updated_at?: string;
  user?: GithubUser | null;
  head?: GithubRef;
  base?: GithubRef;
}

export function githubApiBase(host: string): string {
  const hostname = host.split(':')[0];
  return hostname === 'github.com' ? 'https://api.github.com' : `https://${host}/api/v3`;
}

interface GithubErrorEntry {
  message?: string;
  resource?: string;
  field?: string;
  code?: string;
}

function githubErrorDetail(entry: GithubErrorEntry | string): string {
  if (typeof entry === 'string') return entry;
  if (entry.message) return entry.message;
  const parts = [entry.resource, entry.field, entry.code].filter(Boolean).join(' ');
  if (!parts) return '';
  if (entry.field === 'head' && entry.code === 'invalid') {
    return `${parts} — 源分支在此远端上不存在（是否已推送？）`;
  }
  return parts;
}

const TOKEN_REFUSAL = /resource not accessible/i;

export function explainGithubCreateRefusal(error: unknown, targetRepo: string | null): unknown {
  if (!(error instanceof ForgeError) || error.status !== 403 || !TOKEN_REFUSAL.test(error.message)) return error;
  const said = /[（(]\d+[）)]: (.*)$/.exec(error.message)?.[1];
  const hint = targetRepo
    ? `GitHub 拒绝在 ${targetRepo} 打开拉取请求。细粒度令牌只能作用于创建它所属账户的仓库，因此无法向你不拥有的仓库打开拉取请求。请改用带 repo 权限的经典令牌（公开仓库用 public_repo 即可）后重试。`
    : 'GitHub 拒绝打开拉取请求：该令牌无法在此仓库写入拉取请求。细粒度令牌需要「拉取请求：读写」权限，经典令牌则需要 repo 权限。';
  return new ForgeError(said ? `${hint} GitHub 表示：${said}。` : hint, error.forge, error.status);
}

export function githubMessage(body: string): string | null {
  try {
    const parsed = JSON.parse(body) as {
      message?: string;
      errors?: Array<GithubErrorEntry | string>;
    };
    const detail = parsed.errors?.map(githubErrorDetail).filter(Boolean).join('; ');
    if (parsed.message && detail) return `${parsed.message}: ${detail}`;
    return detail || parsed.message || null;
  } catch {
    return null;
  }
}

export function githubForgeProvider(remote: ForgeRemote, http: HttpClient): ForgeProvider {
  const apiBase = githubApiBase(remote.host);
  const repoPath = `${remote.owner}/${remote.repo}`;

  const requestJson = createForgeJsonRequest(http, 'github', 'GitHub', githubMessage);
  const request = (method: 'GET' | 'POST', path: string, payload?: unknown): Promise<unknown> =>
    requestJson(`${apiBase}${path}`, method, payload);

  const mapPull = (pull: GithubPull): PullRequestInfo => {
    const headRepo = pull.head?.repo?.full_name ?? null;
    return {
      number: pull.number,
      title: pull.title ?? `#${pull.number}`,
      author: pull.user?.login ?? 'unknown',
      authorAvatarUrl: pull.user?.avatar_url ?? null,
      sourceBranch: pull.head?.ref ?? '',
      targetBranch: pull.base?.ref ?? '',
      url: pull.html_url ?? remote.webUrl,
      state: pull.merged_at ? 'merged' : pull.state === 'closed' ? 'closed' : 'open',
      isDraft: pull.draft === true,
      isFromFork: headRepo === null || headRepo.toLowerCase() !== repoPath.toLowerCase(),
      headSha: pull.head?.sha ?? '',
      createdAt: toUnix(pull.created_at),
      updatedAt: toUnix(pull.updated_at),
    };
  };

  return {
    kind: 'github',
    label: 'GitHub',
    async listOpenPullRequests(): Promise<PullRequestInfo[]> {
      const data = (await request(
        'GET',
        `/repos/${repoPath}/pulls?state=open&sort=updated&direction=desc&per_page=50`,
      )) as GithubPull[];
      if (!Array.isArray(data)) throw new ForgeError('GitHub 返回了意外的响应', 'github');
      return data.map(mapPull);
    },
    async defaultBranch(): Promise<string> {
      const data = (await request('GET', `/repos/${repoPath}`)) as { default_branch?: string };
      return data.default_branch ?? 'main';
    },
    async authorAvatar({ sha }): Promise<string | null> {
      const data = (await request('GET', `/repos/${repoPath}/commits/${sha}`)) as {
        author?: { avatar_url?: string | null } | null;
      };
      return data.author?.avatar_url ?? null;
    },
    async listReviewerCandidates(): Promise<ForgeUser[]> {
      const data = (await request(
        'GET',
        `/repos/${repoPath}/collaborators?per_page=100`,
      )) as Array<{ login?: string; name?: string | null; avatar_url?: string }>;
      if (!Array.isArray(data)) return [];
      return data
        .filter((user) => user.login)
        .map((user) => ({
          id: user.login as string,
          username: user.login as string,
          name: user.name ?? (user.login as string),
          avatarUrl: user.avatar_url ?? null,
        }));
    },
    async createPullRequest(input: CreatePullRequestInput): Promise<PullRequestInfo> {
      const head = input.sourceRepo ? `${input.sourceRepo.owner}:${input.sourceBranch}` : input.sourceBranch;
      let data: GithubPull;
      try {
        data = (await request('POST', `/repos/${repoPath}/pulls`, {
          title: input.title,
          head,
          base: input.targetBranch,
          body: input.body,
          draft: input.draft,
        })) as GithubPull;
      } catch (error) {
        throw explainGithubCreateRefusal(error, input.sourceRepo ? repoPath : null);
      }
      const pr = mapPull(data);
      if (input.reviewerIds?.length) {
        try {
          await request('POST', `/repos/${repoPath}/pulls/${pr.number}/requested_reviewers`, {
            reviewers: input.reviewerIds,
          });
        } catch {
          return pr;
        }
      }
      return pr;
    },
    checkoutSpec(pr: PullRequestInfo): PullRequestCheckoutSpec | null {
      return pullRequestCheckoutSpec('github', pr);
    },
  };
}
