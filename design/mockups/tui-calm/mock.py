"""Mocks of `wisp tui` in the app's calm look, drawn on a real grid of terminal cells (one char, one ink, one paper),
so nothing here is out of ratatui's reach. python3 mock.py -> *.html, then sh shot.sh -> *.png"""
import html, pathlib

DARK = dict(bg='#111111', side='#0c0c0c', up='#1b1b1b', hov='#262626', ink='#ededed', mut='#a0a0a0', dim='#6e6e6e',
            ask='#f0b35a', run='#7d9bff', fin='#5fc99a', bad='#f08a80', main='#ededed', on='#111111')
LIGHT = dict(bg='#ffffff', side='#f7f7f6', up='#f3f3f2', hov='#e6e6e4', ink='#1b1b1b', mut='#666666', dim='#8c8c8c',
             ask='#8f5400', run='#2f5bea', fin='#147a4e', bad='#bd3a2c', main='#1b1b1b', on='#ffffff')

CSS = '''body{margin:0;background:%s;font:15px/20px Menlo,monospace}#g{display:inline-block;padding:10px}
#g div{height:20px;display:flex}i{font-style:normal;display:flex;height:20px}
b{font-weight:inherit;width:9px;height:20px;overflow:hidden;display:block;flex:none;white-space:pre}'''

# a terminal draws half blocks edge to edge; a browser's font leaves a seam
EDGE = {c: f'<b style="background:linear-gradient({d},currentColor 50%,transparent 50%)"></b>' for c, d in (('▄', '0deg'), ('▀', '180deg'))}


class G:
    def __init__(s, w, h, th):
        s.w, s.h, s.t = w, h, th
        s.c = [[(' ', 'ink', 'bg', False) for _ in range(w)] for _ in range(h)]

    def fill(s, x, y, w, h, bg, clear=False):
        for j in range(y, min(y + h, s.h)):
            for i in range(x, min(x + w, s.w)):
                ch, fg, _, b = s.c[j][i]
                s.c[j][i] = (' ' if clear else ch, fg, bg, b)

    def put(s, x, y, t, fg='ink', b=False, bg=None):
        for ch in t:
            if 0 <= x < s.w and 0 <= y < s.h:
                s.c[y][x] = (ch, fg, bg or s.c[y][x][2], b)
            x += 1
        return x

    def parts(s, x, y, *ps):
        for p in ps:
            x = s.put(x, y, *(p if isinstance(p, tuple) else (p,)))
        return x

    def right(s, x, y, t, fg='mut', b=False):
        s.put(x - len(t), y, t, fg, b)

    def card(s, x, y, w, h, bg='up'):
        """a surface with half a line of padding over and under"""
        under = s.c[y][x][2]
        for i in range(x, x + w):
            s.c[y][i] = ('▄', bg, under, False)
            s.c[y + h - 1][i] = ('▀', bg, under, False)
        s.fill(x, y + 1, w, h - 2, bg, True)

    def btn(s, x, y, key, t, main=False):
        bg, fg, k = ('main', 'on', 'on') if main else ('hov', 'ink', 'mut')
        x = s.put(x, y, f' {key} ', k, False, bg)
        return s.put(x, y, f'{t} ', fg, True, bg) + 1

    def html(s):
        out = []
        for row in s.c:
            i, line = 0, ''
            while i < s.w:
                j = i
                while j < s.w and row[j][1:] == row[i][1:]:
                    j += 1
                _, fg, bg, b = row[i]
                cells = ''.join(EDGE.get(r[0]) or f'<b>{html.escape(r[0])}</b>' for r in row[i:j])
                line += f'<i style="color:{s.t[fg]};background:{s.t[bg]};font-weight:{700 if b else 400}">{cells}</i>'
                i = j
            out.append(f'<div>{line}</div>')
        return f'<meta charset=utf8><style>{CSS % s.t["bg"]}</style><div id=g>{"".join(out)}</div>'


ME = 'Draw only the rows on screen'
TEST = 'npm test -- list'
PROJ = [('wisp', [('ask', 'Sign and package the macOS build', '2m'), ('run', ME, '14m'), ('run', 'Rewrite the install guide', '9m'),
                  ('fin', 'Fix the flaky reconnect test', '1m'), ('fin', 'Why is the list query slow', '40m')]),
        ('grid', [('ask', 'Migrate the grid box image', '5h')]),
        ('mobile', [('run', 'Bump the Android app to SDK 36', '4m')]),
        ('api', [('ask', 'Add rate limiting to /login', '12m')])]
NEEDS = [('Can I use your Developer ID key to sign this build?', 'Sign and package the macOS build', '2m', ['Allow once', 'Don’t sign']),
         ('The new runsc won’t start our image. Pin the old version, or patch the image?', 'Migrate the grid box image', '5h',
          ['Pin the old version', 'Patch the image']),
         ('#213 is ready to merge', 'Add rate limiting to /login', '12m', ['Merge', 'Look first'])]
WORK = [('Bump the Android app to SDK 36', 'Building the debug app', 'the grid', '4m'),
        (ME, 'Fixing the check that failed on #1568, 2 helpers', 'studio', '14m'),
        ('Rewrite the install guide', 'Reading apps/docs/install.md', 'studio', '9m')]
DONE = [('Fix the flaky reconnect test', 'The socket was read once too often.', '1m'),
        ('Why is the list query slow', 'A missing index on state; 41 ms is 3 ms.', '40m')]
MARK = dict(ask='●', run='⠹', fin='✓', bad='✗')
TASK_KEYS = [('esc', 'tasks'), ('^K', 'search'), ('t', 'activity'), ('d', 'changes'), ('?', 'keys')]
HOME_KEYS = [('j k', 'move'), ('1 2', 'answer'), ('↵', 'open'), ('e', 'settle'), ('l', 'for later'), ('?', 'keys')]


def cut(t, n):
    return t if len(t) <= n else t[:n - 1] + '…'


def sidebar(g, w, sel):
    g.fill(0, 0, w, g.h, 'side')
    y = 1
    for k, n, r in [('n', 'New task', ''), ('^K', 'Search', ''), ('gh', 'Home', '3'), ('gc', 'Crew', ''), ('ga', 'Automations', ''),
                    ('gm', 'My Stuff', '')]:
        if n == sel:
            g.fill(1, y, w - 2, 1, 'hov')
        g.put(2, y, n, 'ink' if n == sel else 'mut', n == sel)
        if r:
            g.right(w - 5, y, r, 'ask')
        g.right(w - 2, y, k, 'dim')
        y += 1
    for p, ts in PROJ:
        y += 1
        g.put(2, y, p, 'dim')
        y += 1
        for st, t, a in ts:
            if t == sel:
                g.fill(1, y, w - 2, 1, 'hov')
            g.put(2, y, MARK[st], st)
            g.put(4, y, cut(t, w - 11), 'ink', t == sel)
            g.right(w - 2, y, a, 'dim')
            y += 1
    g.put(2, g.h - 2, 'Settled', 'mut')
    g.right(w - 2, g.h - 2, 'gs', 'dim')


def box(g, x, y, w, hint, computer='This computer', focus=True):
    g.card(x, y, w, 5)
    g.put(x + (3 if focus else 2), y + 1, hint, 'dim')
    if focus:
        g.put(x + 2, y + 1, '▏', 'ink')
    g.parts(x + 2, y + 3, ('Claude Code', 'ink'), (' Opus 5.6', 'mut'), (f'   {computer}', 'mut'), ('   Full auto', 'mut'))
    g.right(x + w - 2, y + 3, '↵ send', 'dim')


def said(g, x, y, w, t, right):
    """what you said: a bubble on the right as in the app, or a full-width band"""
    n = len(t) + 4 if right else w
    x = x + w - n if right else x
    g.card(x, y, n, 3)
    g.put(x + 2, y + 1, t)
    return y + 4


def now(g, x, y):
    g.parts(x, y, ('✓ ', 'dim'), ('Read the failed job’s log', 'mut'), (' ›', 'dim'))
    g.parts(x, y + 1, ('⠹ ', 'run'), ('Running the list tests', 'ink', True), (f'  {TEST}', 'mut'), ('  12s', 'dim'))


def feed(g, x, y, w, right=True):
    y = said(g, x, y, w, 'The list draws all 5,000 rows. Draw only what is on screen.', right)
    g.parts(x, y, ('Worked for 6m 12s, 14 steps', 'mut'), (' ›', 'dim'))
    y += 2
    g.parts(x, y, ('Only the rows on screen are drawn now.', 'ink', True), ' A list of 5,000 tasks scrolls at 60 fps;')
    g.put(x, y + 1, 'it was 31. Rows keep their place while others arrive above them.')
    y += 3
    g.parts(x, y, ('✓ ', 'fin'), ('48 passed', 'ink', True), (f'  {TEST}', 'mut'))
    g.parts(x, y + 1, ('M ', 'mut'), 'packages/ui/src/VirtualList.tsx', ('  +48', 'fin'), (' −12', 'bad'))
    y += 3
    now(g, x, said(g, x, y, w, 'Fix the check that failed on #1568', right))


def strip(g, x, y):
    g.parts(x + 2, y, ('⠹ ', 'run'), ('Step 3 of 3', 'mut'), ('    ◎ ', 'mut'), ('Goal round 2', 'mut'), ('    ✗ ', 'bad'), '#1568',
            (' node 22 failed', 'mut'), ('    2 helpers', 'mut'))


def head(g, x, y, right, stop=True):
    g.parts(x, y, (ME, 'ink', True), ('   wisp / virtual-list', 'mut'))
    n = 8 + (9 if stop else 0)
    end = g.parts(right - n, y, ('+48', 'fin'), (' −12', 'bad'))
    if stop:
        g.parts(end, y, ('   s ', 'dim'), 'Stop')


def keys(g, x, y, ks):
    for k, t in ks:
        x = g.parts(x, y, (k, 'mut'), (f' {t}   ', 'dim'))


def home(g, x, w, y=2):
    g.put(x, y, 'Three tasks need you', 'ink', True)
    g.put(x, y + 1, '3 working, 2 finished', 'mut')
    y += 3
    for i, (q, t, a, bs) in enumerate(NEEDS):
        g.card(x, y, w, 6, 'up')
        g.put(x + 2, y + 1, cut(q, w - 4), 'ink', True)
        g.parts(x + 2, y + 2, ('● ', 'ask'), (t, 'mut'))
        g.right(x + w - 2, y + 2, a, 'dim')
        bx = x + 2
        for n, b in enumerate(bs):
            bx = g.btn(bx, y + 4, str(n + 1), b, n == 0)
        y += 6
    y += 1
    g.put(x, y, 'Working', 'dim')
    y += 1
    for t, d, c, a in WORK:
        g.parts(x, y, ('⠹ ', 'run'), (t, 'ink', True))
        g.right(x + w, y, f'{c}  {a:>3}', 'dim')
        g.put(x + 2, y + 1, d, 'mut')
        y += 2


def work_box(g, x, w):
    strip(g, x, 36)
    box(g, x, 37, w, 'Add something for when it finishes this', 'studio')


def new_box(g, x, w):
    g.fill(x, 37, w, 7, 'bg', True)
    box(g, x, 37, w, 'What should we work on?', focus=False)
    keys(g, x + 2, 42, HOME_KEYS)


def a_task(th):
    g = G(160, 44, th)
    sidebar(g, 36, ME)
    head(g, 39, 1, 158)
    feed(g, 51, 4, 94)
    work_box(g, 51, 94)
    keys(g, 53, 42, TASK_KEYS)
    return g


def a_home(th):
    g = G(160, 44, th)
    sidebar(g, 36, 'Home')
    home(g, 51, 94)
    new_box(g, 51, 94)
    return g


def b_task(th):
    g = G(160, 44, th)
    x, w = 30, 100
    head(g, x, 1, x + w, stop=False)
    feed(g, x, 4, w, right=False)
    work_box(g, x, w)
    g.parts(x + 2, 42, ('● ', 'ask'), '3 need you', ('   ⠹ ', 'run'), ('3 working', 'mut'), ('   ✓ ', 'fin'), ('2 finished', 'mut'))
    g.right(x + w - 2, 42, 'esc tasks   ^K search   ? keys', 'dim')
    return g


def b_home(th):
    g = G(160, 44, th)
    home(g, 30, 100)
    new_box(g, 30, 100)
    return g


def c_task(th):
    g = G(160, 44, th)
    S, y = 58, 1
    g.fill(0, 0, S, 44, 'side')
    g.put(2, y, 'Needs you', 'dim')
    y += 1
    for q, t, a, bs in NEEDS:
        g.parts(2, y, ('● ', 'ask'), (cut(t, S - 12), 'ink', True))
        g.right(S - 2, y, a, 'dim')
        g.put(4, y + 1, cut(q, S - 7), 'mut')
        g.parts(4, y + 2, ('1 ', 'dim'), bs[0], ('   2 ', 'dim'), bs[1])
        y += 4
    g.put(2, y, 'Working', 'dim')
    y += 1
    for t, d, c, a in WORK:
        if t == ME:
            g.fill(1, y, S - 2, 2, 'hov')
        g.parts(2, y, ('⠹ ', 'run'), (t, 'ink', True))
        g.right(S - 2, y, a, 'dim')
        g.put(4, y + 1, cut(d, S - 7), 'mut')
        y += 3
    g.put(2, y, 'Finished', 'dim')
    y += 1
    for t, d, a in DONE:
        g.parts(2, y, ('✓ ', 'fin'), (t, 'ink', True))
        g.right(S - 2, y, a, 'dim')
        g.put(4, y + 1, cut(d, S - 7), 'mut')
        y += 3
    g.put(2, 42, 'For later 1    Settled', 'dim')
    head(g, S + 4, 1, 156)
    feed(g, S + 4, 4, 94, right=False)
    work_box(g, S + 4, 94)
    keys(g, S + 6, 42, TASK_KEYS)
    return g


def narrow(th):
    g = G(80, 30, th)
    head(g, 2, 1, 78, stop=False)
    now(g, 2, said(g, 2, 3, 76, 'Fix the check that failed on #1568', True))
    strip(g, 2, 22)
    box(g, 2, 23, 76, 'Add something for when it finishes this', 'studio')
    keys(g, 4, 28, TASK_KEYS)
    return g


here = pathlib.Path(__file__).parent
for f in (a_task, a_home, b_task, b_home, c_task, narrow):
    for m, th in (('dark', DARK), ('light', LIGHT)):
        (here / f'{f.__name__.replace("_", "-")}-{m}.html').write_text(f(th).html())
