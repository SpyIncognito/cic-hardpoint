#!/usr/bin/env python3
"""Compare the format 2 dump (old) with the format 3 dump (new) and list every difference, each
with its explanation where it is a known, intended change. Prints Markdown.

For every widget: its add-list entry, heading, default type and offered types. For every widget
and type both have: the name the picker shows, the text each box shows with nothing set, and
what its presses send, held and plain, with the flip guard (plain, guard, flip, next or
sequence), what each press area sends for each game reading, and the page's hold and inSeat for
each press."""
import json
import sys

SHOW = {'slot.label': 'label', 'slot.word': 'short', 'slot.short': 'short'}


def add_list(d):
    ids = {w['id'] for w in d['widgets']}
    absorbed = set()
    for kind, look, of, widget, to, title, word in d['migrations']:
        if widget in ids and kind in ('action', 'widget') and of and of != widget and of in ids:
            absorbed.add(of)
    return {w['id'] for w in d['widgets'] if w['id'] not in absorbed and (w['generated'] or w['looks'])}


def norm_box(b):
    d = (b or {}).get('default') or {}
    if 'text' in d:
        return ('text', d['text'])
    if 'value' in d:
        v = d['value']
        return ('show', SHOW.get(v, v))
    return ('none', '')


def sends(look):
    out = {}
    for s in look['sends']:
        if s.get('sent'):
            out.setdefault((s['sent'], bool(s['hold'])), set()).add(s['kind'])
        elif s.get('kind', '').startswith('sequence:'):
            out.setdefault((s['kind'], False), set()).add(s['kind'])
    return out


# Format 2's latch drew pressed or unpressed from the game's reading of its switch, and pressed
# from what it drew: with a reading, only the shown state that reading gives is pressed.
SHOWN_AT = {'pressed': 'on', 'unpressed': 'off'}


def by_area(look, held=False):
    """Each press area, in the order the dump gives them: {reading: the actions it sends then}.
    An old (format 2) area of a switch, pressed from a shown state, counts only the shown state
    the reading gives; with no reading, only the press before anything is shown. With `held`,
    each action comes with whether the page holds for it."""
    rows = {}
    for s in look['sends']:
        if 'area' not in s or not (s.get('sent') or s.get('kind', '').startswith('sequence:')):
            continue
        rows.setdefault(s['area'], []).append(s)
    out = {}
    for area, sends in rows.items():
        old = 'control' not in sends[0]
        # With no reading at all (an action's latch) the shown state is the last press, as the
        # new build's next state after the last press: every shown state counts.
        reads = any(s.get('reported') is not None for s in sends)
        shown = old and reads and any(s.get('from') is not None for s in sends)
        for s in sends:
            r, f = s.get('reported'), s.get('from') if old else None
            if shown and r is None and f is not None:
                continue
            if shown and r is not None:
                if f is None:
                    continue
                if f in SHOWN_AT and SHOWN_AT[f] != r.split('.')[-1]:
                    continue
            sent = s.get('sent') or s['kind']
            out.setdefault(area, {}).setdefault(r, set()).add((sent, bool(s.get('pageHold'))) if held else sent)
    return out


def sides(look):
    """An old area's rocker side (p_left is the left side), where the dump names one."""
    return {s['area']: s['side'] for s in look['sends'] if 'area' in s and s.get('side')}


def position_order(look):
    """The positions of the look's data in the order its sends were read (lights.on, lights.off)."""
    order = []
    for s in look['sends']:
        r = s.get('reported')
        if r and r.split('.')[-1] not in order:
            order.append(r.split('.')[-1])
    return order


def matched_areas(old_look, new_look):
    """Old press areas with the new ones they became: by id, then by a typed rocker's side, then
    format 2's per-position areas (p_<position>, from pressEach) in position order with the new
    areas left, in drawing order.
    Answers the pairs and the areas of either side left unmatched."""
    oa, na = by_area(old_look), by_area(new_look)
    pairs = [(a, a) for a in oa if a in na]
    old_left = [a for a in oa if a not in na]
    new_left = [a for a in na if a not in oa]
    # A typed rocker's area presses its side: p_left is the left side, the new area `left`.
    side = sides(old_look)
    for a in list(old_left):
        if side.get(a) in new_left:
            pairs.append((a, side[a]))
            old_left.remove(a)
            new_left.remove(side[a])
    order = position_order(old_look)
    each = sorted((a for a in old_left if a.startswith('p_') and a[2:] in order), key=lambda a: order.index(a[2:]))
    if each and len(each) == len(new_left):
        pairs += list(zip(each, new_left))
        old_left = [a for a in old_left if a not in each]
        new_left = []
    return pairs, old_left, new_left


def at_reading(sends, r):
    """What an area sends with the game reporting `r`; a press that does not read sends the same
    whatever is reported."""
    if r in sends:
        return sends[r]
    return sends.get(None, set()) if all(k is None for k in sends) else None


PRESSES = {'areas': 0, 'readings': 0}


def press_by_press(old_look, new_look):
    """Per press area and per game reading, what was sent before and what is sent now: a swap
    between two areas leaves the look's pooled sends the same, and shows here."""
    oa, na = by_area(old_look), by_area(new_look)
    pairs, old_left, new_left = matched_areas(old_look, new_look)
    out = []
    for o, n in pairs:
        PRESSES['areas'] += 1
        for r in sorted(set(oa[o]) | set(na[n]), key=lambda x: (x is not None, x or '')):
            before, now = at_reading(oa[o], r), at_reading(na[n], r)
            if before is not None and now is not None:
                PRESSES['readings'] += 1
            if before is not None and now is not None and before != now:
                out.append(f'press area {o}{"" if o == n else f" (now {n})"}, '
                           f'{"no reading" if r is None else f"reading {r}"}: '
                           f'{"/".join(sorted(before))} -> {"/".join(sorted(now))}')
    for a in old_left:
        out.append(f'press area {a} has no new area')
    for a in new_left:
        out.append(f'press area {a} is new')
    return out


def press_holds(old_look, new_look):
    """Per press area and per game reading, whether the page holds for the press, before and now."""
    oa, na = by_area(old_look, True), by_area(new_look, True)
    pairs, _, _ = matched_areas(old_look, new_look)
    out = []
    for o, n in pairs:
        for r in sorted(set(oa[o]) | set(na[n]), key=lambda x: (x is not None, x or '')):
            before, now = at_reading(oa[o], r), at_reading(na[n], r)
            if before is None or now is None or {h for _, h in before} == {h for _, h in now}:
                continue
            says = lambda sends: '/'.join(f'{a}{" (held)" if h else ""}' for a, h in sorted(sends))
            out.append(f'press area {o}{"" if o == n else f" (now {n})"}, '
                       f'{"no reading" if r is None else f"reading {r}"}: the page sends '
                       f'{says(before)} -> {says(now)}')
    return out


def in_seat(look):
    return sorted({bool(s.get('inSeat')) for s in look['sends']})


def explain_send(w, old, new):
    """Known reasons a look's sends differ."""
    if w['type'] == 'sequence':
        return 'a sequence widget runs its steps on a sequence type, as before'
    o_kinds = set().union(*old.values()) if old else set()
    n_kinds = set().union(*new.values()) if new else set()
    if set(old) == set(new) and o_kinds == {'guard'} and n_kinds == {'flip'}:
        return ('the same in effect: format 2\'s latch took its side from the game\'s reading of the switch and '
                'set the other under the flip guard, which sends nothing without a fresh reading; format 3 flips '
                'from that reading and sends nothing without one')
    return None


def explain_area(w, line, old, new):
    """Known reasons one press area sends otherwise than before."""
    if w['type'] == 'sequence':
        return 'a sequence widget runs its steps on a sequence type, as before'
    return None


def main(old_path, new_path):
    old = json.load(open(old_path))
    new = json.load(open(new_path))
    ow = {w['id']: w for w in old['widgets']}
    nw = {w['id']: w for w in new['widgets']}
    lines = ['# Format 3 acceptance: the last format 2 build against this build', '']
    counts = {'explained': 0, 'unexplained': 0}

    def diff(text, why):
        counts['explained' if why else 'unexplained'] += 1
        lines.append(f'- {text}' + (f' *({why})*' if why else ' **(not explained)**'))

    oa, na = add_list(old), add_list(new)
    lines += ['## The add list', '', f'{len(oa)} entries before, {len(na)} after.', '']
    for i in sorted(oa - na):
        diff(f'`{i}` is no longer in the add list', None)
    for i in sorted(na - oa):
        diff(f'`{i}` is new in the add list', None)
    lines += ['', '## Per widget', '']
    for wid in sorted(set(ow) | set(nw)):
        o, n = ow.get(wid), nw.get(wid)
        if not o or not n:
            diff(f'`{wid}` is only in the {"old" if o else "new"} build', None)
            continue
        if o['group'] != n['group']:
            diff(f'`{wid}` heading {o["group"]!r} -> {n["group"]!r}', None)
        if o['default'] != n['default']:
            diff(f'`{wid}` default type {o["default"]} -> {n["default"]}', None)
        on, nn = [l['name'] for l in o['looks']], [l['name'] for l in n['looks']]
        seq = o['type'] == 'sequence'
        gone, added = [x for x in on if x not in nn], [x for x in nn if x not in on]
        if gone:
            diff(f'`{wid}` no longer offers {", ".join(gone)}',
                 'a sequence widget offers the sequence types, which share the drawings' if seq else None)
        if added:
            why = 'the sequence types made from the looks a sequence could use' if seq else None
            if not why and o['generated'] and o['type'] == 'switch' and all(a.startswith('push-') for a in added):
                why = ('a generated switch offers every type that fits under `*`, the plain pushes too; format 2 left '
                       'them out because the push children every switch inherited drew the same looks')
            diff(f'`{wid}` now offers {", ".join(added)}', why)
        nl = {l['name']: l for l in n['looks']}
        for ol in o['looks']:
            l = nl.get(ol['name'])
            if not l:
                continue
            # The name the picker shows for the choice.
            if ol.get('title') != l.get('title'):
                diff(f'`{wid}` {ol["name"]}: name {ol.get("title")!r} -> {l.get("title")!r}', None)
            ob = [norm_box(b) for b in ol['boxes'].values()]
            nb = [norm_box(b) for b in l['boxes'].values()]
            if ob != nb:
                extra = len(nb) - len(ob)
                why = ('the rocker\'s side words are text boxes now (spec section 2)'
                       if extra > 0 and ob == nb[:len(ob)] else None)
                renamed = [(a, b) for a, b in zip(ob, nb) if a != b]
                if not why and extra == 0 and all(a == ('show', 'box.word') and b[1].startswith('text.') for a, b in renamed):
                    why = ('format 2\'s `box.word` (another box\'s words) is named `text.<id>` in format 3; '
                           'the same box is shown')
                diff(f'`{wid}` {ol["name"]}: text boxes {ob} -> {nb}', why)
            so, sn = sends(ol), sends(l)
            if so != sn:
                gone = sorted(set(so) - set(sn), key=str)
                added = sorted(set(sn) - set(so), key=str)
                kinds = sorted((k for k in set(so) & set(sn) if so[k] != sn[k]), key=str)
                parts = []
                if gone:
                    parts.append('no longer sends ' + ', '.join(f'{a}{" (held)" if h else ""}' for a, h in gone))
                if added:
                    parts.append('now sends ' + ', '.join(f'{a}{" (held)" if h else ""}' for a, h in added))
                for k in kinds:
                    parts.append(f'{k[0]} as {"/".join(sorted(so[k]))} -> {"/".join(sorted(sn[k]))}')
                diff(f'`{wid}` {ol["name"]}: ' + '; '.join(parts), explain_send(o, so, sn))
            # Press by press: what each area sends for each reading, so a swap between areas shows.
            for line in press_by_press(ol, l):
                diff(f'`{wid}` {ol["name"]}: {line}', explain_area(o, line, so, sn))
            # The page's hold and inSeat for each press, as format 3 decides them.
            for line in press_holds(ol, l):
                diff(f'`{wid}` {ol["name"]}: {line}',
                     'Format 3 rule: hold per action and per state entered, so a press holds only when the action '
                     'it sends is set to hold')
            io, inn = in_seat(ol), in_seat(l)
            if io != inn:
                diff(f'`{wid}` {ol["name"]}: in seat {io} -> {inn}',
                     'Format 3 rule: inSeat on the action or data entry, per control')
    lines += ['', f'{counts["explained"] + counts["unexplained"]} differences: '
              f'{counts["explained"]} explained, {counts["unexplained"]} not explained.',
              f'Add list: {len(oa)} before, {len(na)} after, {len(oa ^ na)} by id differ.',
              f'Press by press: {PRESSES["areas"]} press areas matched, {PRESSES["readings"]} area and reading '
              f'pairs compared.']
    print('\n'.join(lines))


if __name__ == '__main__':
    main(*sys.argv[1:3])
