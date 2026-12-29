// Fills the plan from the issues on GitHub.
//   gh issue list --state all --json number,title,body,labels,state,stateReason,milestone,closedAt,url,reactionGroups --limit 200 > issues.json
//   node build.mjs issues.json [the folder of the site]
// An issue is on the plan when it has the label "plan". Open ones stand under "Working on now" with the label "now", and
// under "Next" without it. Closed ones stand under "Done lately", the latest six. The first paragraph of the issue is the
// text of its card, its milestone is the version, and its thumbs-up are the votes. Everything in an issue is somebody
// else's words, so all of it is escaped, and no HTML or address in it ever reaches the page.
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const REPO = 'https://github.com/linkoinsight/windfall/issues/', FEW = 4, LATEST = 6, LONG = 150;
const NUMBERS = ['no', 'one', 'two', 'three', 'four', 'five', 'six', 'seven', 'eight', 'nine', 'ten', 'eleven', 'twelve'];

export const escape = text => String(text ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);

// The first paragraph that is plain text, without GitHub's signs for bold, links and code.
export function firstWords(body) {
  const plain = String(body ?? '').replace(/\r/g, '').replace(/<!--[\s\S]*?(-->|$)/g, '').replace(/```[\s\S]*?(```|$)/g, '');
  const paragraph = plain.split(/\n\s*\n/).map(p => p.split('\n').filter(l => !/^\s*(#|>|[-*+] |\d+\. |\||!\[|<)/.test(l)).join(' ')
    .replace(/!\[[^\]]*\]\([^)]*\)/g, '').replace(/\[([^\]]+)\]\([^)]*\)/g, '$1').replace(/<[^>]*>/g, '').replace(/[*_`~]+/g, '').replace(/\s+/g, ' ').trim()).find(Boolean) ?? '';
  if (paragraph.length <= LONG) return paragraph;
  return paragraph.slice(0, LONG).replace(/\s+\S*$/, '').replace(/[\s,;:.]+$/, '') + ' …';
}

const has = (issue, name) => (issue.labels ?? []).some(l => String(l.name).toLowerCase() === name);
const votes = issue => (issue.reactionGroups ?? []).filter(g => g.content === 'THUMBS_UP').reduce((n, g) => n + (Number(g.users?.totalCount) || 0), 0);

// Sorted into the three lists. What was closed without being made is not on the plan.
export function sort(issues) {
  const plan = issues.filter(i => has(i, 'plan')), open = plan.filter(i => i.state === 'OPEN');
  const version = i => i.milestone?.title ?? '￿', order = (a, b) => version(a).localeCompare(version(b), 'en', { numeric: true }) || votes(b) - votes(a) || a.number - b.number;
  return {
    now: open.filter(i => has(i, 'now')).sort(order),
    next: open.filter(i => !has(i, 'now')).sort(order),
    done: plan.filter(i => i.state === 'CLOSED' && i.stateReason !== 'NOT_PLANNED' && i.stateReason !== 'DUPLICATE').sort((a, b) => String(b.closedAt).localeCompare(String(a.closedAt))).slice(0, LATEST),
  };
}

export function card(issue, list) {
  const about = firstWords(issue.body), version = issue.milestone?.title?.trim(), n = votes(issue), number = Number(issue.number);
  const when = version && (/^v?\d/.test(version) ? `${list === 'done' ? 'In' : 'For'} ${version.replace(/^v/, '')}` : version);
  const vote = list === 'done' || !Number.isInteger(number) ? '' : `<a class="vote" href="${REPO}${number}" aria-label="Vote on GitHub for: ${escape(issue.title)}">Vote on GitHub</a>`;
  const foot = [when && `<span>${escape(when)}</span>`, vote, list !== 'done' && n > 0 && `<span>${n === 1 ? '1 vote' : `${n} votes`}</span>`].filter(Boolean).join(' ');
  return `      <li><h3>${escape(issue.title)}</h3>${about ? `<p>${escape(about)}</p>` : ''}${foot ? `<p class="v">${foot}</p>` : ''}</li>`;
}

export function column(issues, list) {
  if (!issues.length) return '    <p class="none">Nothing here right now.</p>';
  const cards = issues.map(i => card(i, list)), rest = cards.length - FEW;
  const first = `    <ul class="cards">\n${cards.slice(0, FEW).join('\n')}\n    </ul>`;
  return rest > 0 ? `${first}\n    <details><summary>and ${NUMBERS[rest] ?? rest} more</summary><ul class="cards">\n${cards.slice(FEW).join('\n')}\n    </ul></details>` : first;
}

export function between(page, name, text) {
  const a = `<!-- plan:${name} -->`, z = `<!-- /plan:${name} -->`, from = page.indexOf(a), to = page.indexOf(z);
  if (from < 0 || to < from) throw new Error(`The marks ${a} and ${z} are missing.`);
  return `${page.slice(0, from + a.length)}\n${text}\n    ${page.slice(to)}`;
}

// What was done before there were issues for it stays on the page until the first planned issue is closed.
export function fillPlan(page, issues) {
  const lists = Object.entries(sort(issues)).filter(([name, list]) => name !== 'done' || list.length);
  return lists.reduce((p, [name, list]) => between(p, name, column(list, name)), page);
}

// The front page names the first three that are being made.
export function fillFront(page, issues) {
  const now = sort(issues).now.slice(0, 3);
  return now.length ? between(page, 'front', now.map(i => `    <li>${escape(i.title)}</li>`).join('\n')) : page;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [, , file, site = join(dirname(fileURLToPath(import.meta.url)), '..')] = process.argv;
  if (!file) throw new Error('Give the file with the issues: node build.mjs issues.json');
  const issues = JSON.parse(readFileSync(file, 'utf8')), plan = join(site, 'plan', 'index.html'), front = join(site, 'index.html');
  if (!issues.some(i => has(i, 'plan'))) {
    process.stdout.write('No issue has the label "plan". The page is left as it is.\n');
  } else {
    writeFileSync(plan, fillPlan(readFileSync(plan, 'utf8'), issues));
    writeFileSync(front, fillFront(readFileSync(front, 'utf8'), issues));
    const { now, next, done } = sort(issues);
    process.stdout.write(`now ${now.length}, next ${next.length}, done ${done.length}\n`);
  }
}
