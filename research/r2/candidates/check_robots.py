"""Read each candidate host's robots.txt (and nothing else) and record whether the candidate path may
be fetched, for generic agents and for named AI agents. No page is captured; robots.txt is parsed in
memory and only the derived answers are kept.

The request carries a generic user agent (no project or personal name).
Run:  $PY research/r2/candidates/check_robots.py      -> candidates/robots-<date>.json
"""
from __future__ import annotations

import datetime
import json
import sys
import urllib.error
import urllib.request
import urllib.robotparser
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
UA = 'Mozilla/5.0 (compatible; robots-check/0.1)'
AGENTS = ['*', 'Mozilla/5.0 HeadlessChrome', 'ClaudeBot', 'Claude-User', 'anthropic-ai', 'GPTBot', 'CCBot']


def check(entry):
    host, path = entry['host'], entry.get('path', '/')
    url = f'https://{host}/robots.txt'
    out = dict(host=host, path=path)
    try:
        req = urllib.request.Request(url, headers={'User-Agent': UA})
        with urllib.request.urlopen(req, timeout=10) as r:
            body = r.read(512 * 1024).decode('utf-8', 'replace')
            out['status'] = r.status
    except urllib.error.HTTPError as e:
        out['status'] = e.code
        body = None
    except Exception as e:  # DNS, TLS, timeout: recorded, not hidden
        out['status'] = f'error: {type(e).__name__}'
        return out
    rp = urllib.robotparser.RobotFileParser()
    if body is None:
        # RFC 9309: 4xx means no restrictions; 5xx means assume complete disallow
        rp.parse([] if isinstance(out['status'], int) and 400 <= out['status'] < 500 else ['User-agent: *', 'Disallow: /'])
    else:
        rp.parse(body.splitlines())
    target = f'https://{host}{path}'
    out['allowed'] = {a: rp.can_fetch(a, target) for a in AGENTS}
    return out


def main() -> int:
    pool = json.load(open(HERE / 'pool.json'))
    seen, entries = set(), []
    for e in pool['pages']:
        key = (e['host'], e.get('path', '/'))
        if key not in seen:
            seen.add(key); entries.append(e)
    with ThreadPoolExecutor(12) as ex:
        res = list(ex.map(check, entries))
    day = datetime.date.today().isoformat()
    doc = dict(format='tastir.r2.robots-check/0.1', checked=day, user_agent=UA, agents=AGENTS,
               note='robots.txt only; a later check at capture time is required (robots.txt changes)', results=res)
    (HERE / f'robots-{day}.json').write_text(json.dumps(doc, indent=1, ensure_ascii=False, sort_keys=True) + '\n')
    ok = sum(1 for r in res if r.get('allowed', {}).get('*'))
    print(f'{len(res)} candidates, {ok} allowed for *, errors:',
          sum(1 for r in res if str(r.get('status')).startswith('error')))
    return 0


if __name__ == '__main__':
    sys.exit(main())
