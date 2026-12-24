#!/usr/bin/env python3
"""Convert Hardpoint's format 2 files to format 3 (docs/widget-format-v3.md).

  convert-format3.py shipped [--repo DIR] [--out DIR]
      The shipped catalog, looks, press types, widgets and themes into themes.json,
      actions.json, types.json and widgets/*.json under --out (pages/format3), the retire rows'
      look names into type choices, and prints the inSeat value of every action and data entry.

  convert-format3.py player DIR
      A player's Hardpoint folder: catalog/*.json into actions.json, widgets/*.json (format 2)
      and each widgets/<folder>/widget.json (format 1 or 2, its PNG and WebP pictures to images/)
      into types.json and widgets/*.json, themes/*.json and the theme editor's themes.json into
      format 3's themes.json, and sequences.json into widgets/sequences.json. The old files move to
      DIR/format2-old/, so the load report no longer names them. A format 3 file already there is
      merged into by id; an id it holds with other contents stops the run, and nothing is written over.

Format 3 keeps the catalog keys whole: an action's game category becomes `gameCategory`, and
`category` is its add-list heading, from today's groups.json.
"""
import argparse
import copy
import json
import os
import re
import shutil
import sys

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
# Beside hardpoint.exe the script is shipped/tools/convert-format3.py, and the files it reads are
# the shipped ones: REPO is then the shipped folder, laid out as tools/shipped-files.txt says.
SHIPPED_AS = {'crates/sc-core/src/groups.json': 'catalog/groups.json',
              'pages/format3': 'format3',
              'pages/widgets': 'tools/format2'}


def repo_file(rel):
    """A repo path, or where it is shipped when the script runs from the shipped folder."""
    if os.path.isdir(os.path.join(REPO, 'pages')):
        return os.path.join(REPO, rel)
    for repo, shipped_rel in SHIPPED_AS.items():
        if rel == repo or rel.startswith(repo + '/'):
            return os.path.join(REPO, shipped_rel + rel[len(repo):])
    return os.path.join(REPO, rel)

# ------------------------------------------------------------------ the catalog

HEAD_BY_PREFIX = {'actor': 'Actor', 'location': 'Location', 'power': 'Power', 'weapons': 'Weapons',
                  'flight': 'Flight', 'hud': 'Flight', 'quantum': 'Flight',
                  'contract': 'Session', 'game': 'Session', 'app': 'Session'}


def heading_of(entry_id, entry):
    if entry.get('group'):
        return entry['group']
    return HEAD_BY_PREFIX.get(entry_id.split('.')[0], 'Ship')


def readable(category):
    words = category.replace('_', ' ').strip()
    return words[:1].upper() + words[1:]


def action_heading(game_category, groups):
    words = groups.get('categories', {}).get(game_category) or readable(game_category)
    return f'Actions: {words}'


# A value's keys that a switch does not have (state/values.rs ValueEntry).
VALUE_ONLY_KEYS = ('kind', 'gauge', 'enumText', 'unit', 'fractionAsPercent', 'sentinelText', 'words',
                   'integer', 'derive', 'aliasOf', 'scale')


def convert_actions(values, states, actions, lists, groups):
    """The catalog files as one actions.json: `actions` and `data`, every key kept."""
    out_actions = {}
    for a in actions.get('actions', []):
        e = copy.deepcopy(a)
        name = e.pop('name')
        game = e.pop('category', None)
        if game is not None:
            e['gameCategory'] = game
            e['category'] = action_heading(game, groups)
        e.setdefault('inSeat', False)
        out_actions[name] = e
    data = {}

    def put(entry, kind, heading):
        e = copy.deepcopy(entry)
        i = e.pop('id')
        if 'vehicle' in e:
            e.setdefault('inSeat', bool(e.pop('vehicle')))
        e.setdefault('inSeat', e.get('path', '').startswith('vehicle.'))
        e['dataKind'] = kind
        e['category'] = e.pop('group', None) or heading
        data[i] = e

    value_kinds = {'number': 'number', 'percent': 'number', 'bool': 'flag', 'text': 'text', 'enum': 'state'}
    for v in values.get('values', []):
        put(v, value_kinds.get(v.get('kind', 'number'), 'number'), heading_of(v['id'], v))
    for t in states.get('toggles', []):
        twin = data.get(t['id'])
        put(t, 'switch', heading_of(t['id'], t))
        if twin:
            # A value and a switch with one id are one entry: the switch, plus the value's own
            # keys so it still reads as that value, the value's shareable, which decided What I
            # send and the fleet's fields, and the value's inSeat, which decides the reading. The
            # presses keep theirs on the switch's actions.
            e = data[t['id']]
            e.update({k: v for k, v in twin.items() if k in VALUE_ONLY_KEYS})
            e['shareable'] = twin.get('shareable', False)
            e['inSeat'] = twin['inSeat']
    data = merged_order(data, [t['id'] for t in states.get('toggles', [])])
    for m in states.get('modes', []):
        put(m, 'mode', heading_of(m['id'], m))
    # Format 2 kept the master mode's cycle in code (MASTER_MODE.cycle): a press to its next mode
    # sends it while the game reports no mode.
    if 'master_mode' in data:
        data['master_mode'].setdefault('toggle', 'v_master_mode_cycle')
    for l in lists.get('lists', []):
        put(l, 'list', 'Lists')
    out = {'format': 3, 'actions': out_actions, 'data': data}
    if values.get('enumTexts'):
        out['enumTexts'] = values['enumTexts']
    return out


def merged_order(data, switch_ids):
    """`data` (the values, then the switches that are not values) with each switch moved to just
    before the next value-and-switch after it in `switch_ids`. The core reads values and switches
    each in file order, so both keep their format 1 order."""
    out, waiting = {}, list(switch_ids)
    for i, e in data.items():
        if i in waiting:
            if 'kind' not in e:
                continue
            while waiting[0] != i:
                j = waiting.pop(0)
                out[j] = data[j]
            waiting.pop(0)
        out[i] = e
    for j in waiting:
        out[j] = data[j]
    return out


def in_seat_printout(acts):
    lines = ['# inSeat, as the conversion gives it: true means it works and shows only in a ship\'s seat.',
             '# kind\tid\tinSeat\tcategory']
    for name, e in sorted(acts['actions'].items()):
        lines.append(f"action\t{name}\t{str(e.get('inSeat')).lower()}\t{e.get('category', '')}")
    for i, e in sorted(acts['data'].items()):
        lines.append(f"{e['dataKind']}\t{i}\t{str(e.get('inSeat')).lower()}\t{e.get('category', '')}")
    return '\n'.join(lines) + '\n'


# ------------------------------------------------------------------ themes

GENERIC = {'serif', 'sans-serif', 'monospace', 'cursive', 'fantasy', 'system-ui', 'ui-sans-serif',
           'ui-serif', 'ui-monospace', 'ui-rounded', 'math', 'emoji', 'fangsong'}


def css_stack(names):
    return ', '.join(n if n in GENERIC else f"'{n}'" for n in names)


def convert_themes(files, fonts=None):
    """Theme files (format 1, one per theme) as one themes.json: the shared font list, then each theme."""
    fonts = {} if fonts is None else fonts
    themes = {}
    for t in files:
        renamed = {}
        for face, names in (t.get('faces') or {}).items():
            stack = css_stack(names)
            if face in fonts and fonts[face]['family'] != stack:
                renamed[face] = f"{t['id']}-{face}"
                face = renamed[face]
            fonts.setdefault(face, {'family': stack})
        e = {k: copy.deepcopy(v) for k, v in t.items() if k not in ('format', 'id', 'faces', 'colors', 'font')}
        if 'fonts' in e:
            e['fonts'] = {role: renamed.get(face, face) for role, face in e['fonts'].items()}
        if 'colors' in t:
            e['colours'] = copy.deepcopy(t['colors'])
        if 'font' in t and 'fonts' not in t:
            # An editor-saved theme's one font choice: every role on that face.
            e['fonts'] = {r: t['font'] for r in ('text', 'title', 'label', 'value')}
        themes[t['id']] = e
    return {'format': 3, 'fonts': fonts, 'themes': themes}


# ------------------------------------------------------------------ drawings and types

DRAW_KEYS = ['let', 'tables', 'layers', 'icons', 'images', 'masks', 'state', 'image', 'press',
             'pressEach', 'pressedMs', 'options', 'keyWords']
FITS = {'number', 'flag', 'text', 'state', 'switch', 'mode', 'action', 'list', 'sequence'}
SHOW = {'slot.label': 'label', 'slot.word': 'short', 'slot.short': 'short'}
SEQUENCE_STEPS = 20
PRESS_STATES = {
    # format 2 press type -> format 3 states (name, is, takes an action, format 2 state for its image)
    'single': [('released', None, False, None), ('pressed', None, True, 'pressed')],
    'latch': [('off', 'off', True, 'unpressed'), ('on', 'on', True, 'pressed')],
    'rocker-2': [('rest', None, False, None), ('left', 'on', True, 'left'), ('right', 'off', True, 'right')],
    'rocker-3': [('rest', None, False, None), ('left', 'on', True, 'left'), ('centre', None, True, 'centre'),
                 ('right', 'off', True, 'right')],
}
# format 2 press type -> how its fill slots name the states they enter
FILL_STATE = {'single': {'action': 'pressed'}, 'latch': {'on': 'on', 'off': 'off'},
              'rocker-2': {'left': 'left', 'right': 'right'},
              'rocker-3': {'left': 'left', 'centre': 'centre', 'right': 'right'}}


def sub_names(obj, names):
    """Replace whole names in every formula string."""
    if isinstance(obj, str):
        for a, b in names.items():
            # A name inside a hyphenated word (rock-centre, an image's name) is not that name.
            obj = re.sub(r'(?<![\w.-])' + re.escape(a) + r'(?![\w-])', b, obj)
        return obj
    if isinstance(obj, list):
        return [sub_names(x, names) for x in obj]
    if isinstance(obj, dict):
        return {k: sub_names(v, names) for k, v in obj.items()}
    return obj


def box_numbers(look):
    return {b['id']: n for n, b in enumerate(look.get('textBoxes') or [], start=1)}


def convert_box(b, n, names=None):
    out = {'id': n}
    if b.get('name'):
        out['name'] = b['name']
    if b.get('hint'):
        out['hint'] = b['hint']
    font = b.get('font')
    if b.get('title'):
        out['role'] = 'title'
    elif font in ('title', 'label', 'value'):
        out['role'] = font
    else:
        out['role'] = 'label'
    out['font'] = font if font in ('mono', 'ui') else 'theme'
    if 'left' in b or 'top' in b:
        out['placement_center'] = [b.get('left', 0), b.get('top', 0)]
        if b.get('align'):
            out['align'] = b['align']
        if 'size' in b:
            out['size'] = b['size']
    else:
        out['placed'] = 'drawing'
    if b.get('role'):
        out['colour'] = b['role']
    if b.get('tone'):
        out['tone'] = b['tone']
    if 'text' in b:
        out['default_text'] = b['text']
    elif 'value' in b:
        out['show'] = SHOW.get(b['value']) or sub_names(b['value'], names or {})
    edit = b.get('edit') or {}
    editable = {}
    if edit.get('text'):
        editable['text'] = True
    if out.get('placed') != 'drawing':
        if 'size' in edit:
            editable['size'] = edit['size']
        if 'move' in edit:
            editable['move'] = edit['move']
    if editable:
        out['editable'] = editable
    return out


def text_names(look):
    """A look's own text names re-pointed at its text boxes: `box.<id>` and the word on a cap."""
    nums = box_numbers(look)
    names = {f'box.{i}': f'text.{n}' for i, n in nums.items()}
    words = [i for i, b in enumerate(look.get('textBoxes') or []) if b.get('value') == 'slot.word']
    if 'word' in nums:
        names['slot.word'] = f"text.{nums['word']}"
    elif words:
        names['slot.word'] = f'text.{words[0] + 1}'
    return names


def area_state(send, control_of):
    """A format 2 press area's send as the control and state it now presses."""
    if not isinstance(send, dict):
        return None, 'next'
    slot = send.get('slot')
    if slot and slot != 'action':
        control_of(slot, send)
        if 'set' in send:
            return slot, send['set']
        return slot, 'next'
    if 'set' in send:
        return None, send['set']
    return None, 'next'


class Converter:
    def __init__(self, panel_types, notes):
        self.panel_types = panel_types
        self.notes = notes
        self.drawings = {}
        self.types = {}
        self.drawing_of_look = {}

    # A format 2 look becomes a drawing; its press areas name controls and states.
    def drawing(self, did, look):
        d = {k: copy.deepcopy(look[k]) for k in DRAW_KEYS if k in look}
        d = sub_names(d, text_names(look))
        controls = {}
        main = []

        def control_of(slot, send):
            c = controls.setdefault(slot, {'slot': slot, 'states': {}})
            if 'set' in send:
                c['states'][send['set']] = {'is': send['set']} if send['set'] in ('on', 'off') else {}
            else:
                c['latch'] = True
                c['states'].update({'off': {'is': 'off'}, 'on': {'is': 'on'}})

        for area in d.get('press') or []:
            send = area.pop('send', None)
            for k in ('hold', 'inSeat'):
                if area.pop(k, None) is not None:
                    self.notes.append(f'drawing {did}: its press area {area.get("id")} had a {k} key, dropped')
            control, state = area_state(send, control_of)
            if control:
                area['control'] = control
            else:
                main.append((state, send))
            area['state'] = state
        self.drawings[did] = d
        return d, main, controls

    def rocker_drawing(self, did, look):
        """The rocker: its press areas are its sides, `left` and `right` (and `centre`, which a
        three-way rocker has), each sending its state's assignment, and its words are text boxes."""
        d, _, _ = self.drawing(did, look)
        pe = d.pop('pressEach')
        let = d['let']
        for k in ('aN', 'bN'):
            let.pop(k, None)
        let.update({
            'wA': 'upper(text.2)', 'wB': 'upper(text.3)',
            'aSet': 'state.left.can', 'bSet': 'state.right.can',
            'side': "state.left.on ? 'a' : state.right.on ? 'b' : ''",
            'wt': "state.left.waiting ? 'a' : state.right.waiting ? 'b' : ''",
            'three': 'known(state.centre.label)'})
        d['options'] = {k: v for k, v in d.get('options', {}).items() if k not in ('positions', 'centre')}
        d['optionsOffered'] = {'orientation': {'kind': 'choice', 'values': ['horizontal', 'vertical'],
                                               'label': 'Orientation'}}
        d = sub_names(d, {'centre': 'text.4'})
        d['let']['three'] = 'known(state.centre.label)'

        def area(i, st):
            a = {k: sub_names(pe[k], {'i': str(i)}) for k in ('x', 'y', 'w', 'h')}
            a.update({'id': st, 'state': st, 'show': f'state.{st}.can', 'ring': sub_names(pe['ring'], {'i': str(i)})})
            return a

        d['press'] = [area(0, 'left'), area(1, 'right')]
        self.drawings[did] = d
        return d

    def boxes(self, look):
        names = text_names(look)
        return [convert_box(b, n, names) for n, b in enumerate(look.get('textBoxes') or [], start=1)]

    def fits_of(self, look):
        fits, slots = [], None
        for f in look.get('fits') or []:
            if f.startswith('panel:'):
                if 'panel' not in fits:
                    fits.append('panel')
                slots = slots or copy.deepcopy(self.panel_types.get(f, {}).get('slots'))
            elif f in FITS:
                fits.append(f)
        return fits, slots

    def base_type(self, tid, look, did, press=None, options=None, size=None, name=None):
        """A type over drawing `did`: the look's own presses, or a format 2 press type's states."""
        fits, slots = self.fits_of(look)
        fits = [f for f in fits if f != 'sequence']
        t = {'kind': 'basic', 'name': name or look.get('name', tid)}
        if look.get('tip'):
            t['tip'] = look['tip']
        t['fits'] = fits
        t['size'] = list(size or look.get('size') or [2, 2])
        if look.get('min'):
            t['min'] = look['min']
        if look.get('needs'):
            t['needs'] = copy.deepcopy(look['needs'])
        if slots:
            t['slots'] = slots
        drawing = {'use': did}
        if options:
            drawing['options'] = copy.deepcopy(options)
        t['drawing'] = drawing
        _, main, controls = self.drawing_parts.get(did, (None, [], {}))
        if press:
            states = {}
            for st, is_, takes, f2 in PRESS_STATES[press]:
                s = {'action': True if takes else None}
                if is_ and press != 'single':
                    s['is'] = is_
                img = self.press_images[press].get(f2) if f2 else self.press_images[press].get(None)
                if img:
                    s['image'] = img
                states[st] = s
            if press == 'rocker-3':
                states['centre']['action'] = None
            t['states'] = states
            # Format 2 gave a plain area of a press type with sides the side of its place: the
            # first area presses the first side.
            sides = [st for st, _, takes, _ in PRESS_STATES[press] if takes and st != 'pressed']
            if press in ('rocker-2', 'rocker-3') and did in self.drawings:
                plain = [a for a in self.drawings[did].get('press') or []
                         if a.get('state') == 'next' and 'control' not in a]
                for a, st in zip(plain, sides):
                    a['state'] = st
            if press == 'latch':
                t['latch'] = True
        elif main:
            names = []
            for st, _ in main:
                if st not in names:
                    names.append(st)
            if len(names) > 1 and 'next' in names:
                # A press to the next state beside presses that set positions: the next of those.
                names.remove('next')
            if names == ['next']:
                # A look's own press: a switch's goes to the other side and a mode's to its next
                # position, as format 2 sent them; a press type's single press sends the toggle.
                t['states'] = {'released': {'action': None}, 'pressed': {'is': 'next', 'action': True}}
            else:
                t['states'] = {n: ({'is': n, 'action': True} if n in ('on', 'off') else {'action': True})
                               for n in names}
        if controls:
            t['controls'] = copy.deepcopy(controls)
            for c in t['controls'].values():
                for s in c['states'].values():
                    s['action'] = True
        if look.get('pressedMs') is not None:
            t['pressedMs'] = look['pressedMs']
        t['textBoxes'] = self.boxes(look)
        return t

    def sequence_type(self, tid, look, did, steps=SEQUENCE_STEPS, name=None):
        t = {'kind': 'sequence', 'name': name or look.get('name', tid),
             'tip': look.get('tip', ''), 'fits': ['sequence'], 'size': list(look.get('size') or [2, 2])}
        if look.get('min'):
            t['min'] = look['min']
        t['drawing'] = {'use': did}
        t['states'] = {'released': {'action': None}, 'pressed': {'action': True, 'steps': steps}}
        t['textBoxes'] = self.boxes(look)
        return t


def press_images(press_types):
    out = {}
    for pid, p in press_types.items():
        imgs = {None: p.get('nullImage')}
        for s, v in (p.get('states') or {}).items():
            imgs[s] = v.get('image')
        if p.get('default') and imgs.get(None) is None:
            imgs[None] = imgs.get(p['default'])
        out[pid] = imgs
    return out


# Marks a press type's fill until set_forms() writes it: format 2 sent a fill that enters one
# reported position under the flip guard, and a look's own action as written.
FILL = '_fill'


def positions_set(acts):
    """Each action that enters exactly one reported position: (data id, position)."""
    found = {}
    for did, e in acts['data'].items():
        if e.get('reported', True) is False:
            continue
        if e.get('dataKind') == 'switch':
            sets = [(e[p], p) for p in ('on', 'off') if isinstance(e.get(p), str)]
        elif e.get('dataKind') == 'mode':
            sets = [(p['set'], p['name']) for p in e.get('positions', []) if isinstance(p.get('set'), str)]
        else:
            continue
        for action, pos in sets:
            found.setdefault(action, []).append((did, pos))
    return {a: ps[0] for a, ps in found.items() if len(ps) == 1}


def set_forms(out_files, acts):
    """A fill that enters one reported position becomes `{"set": ...}`; any other stays an action id."""
    sets = positions_set(acts)
    for f in out_files.values():
        for w in f['widgets'].values():
            for entry in w.get('types', {}).values():
                for s in (entry.get('states') or {}).values():
                    if not s.pop(FILL, False) or s.get('action') not in sets:
                        continue
                    did, pos = sets[s['action']]
                    s['action'] = {'set': pos if did == w.get('data') else f'{did}.{pos}'}


def file_widgets(d):
    if 'widgets' in d:
        return d['widgets'] if isinstance(d['widgets'], list) else list(d['widgets'].values())
    return [d['widget']] if 'widget' in d else []


def data_id(w):
    data = w.get('data')
    if isinstance(data, dict):
        for k in ('state', 'value', 'action', 'list'):
            if k in data and len(data) == 1:
                return data[k]
        if 'sequence' in data and len(data) == 1:
            return None
        return copy.deepcopy(data)
    return data


def id_safe(s):
    return re.sub(r'[^a-z0-9-]+', '-', s.lower()).strip('-')


def convert_widgets(files, press_types, panel_types, children_defs, sequences, notes, shipped_types=None):
    """Looks and widgets as types.json and widgets/*.json. `files` is [(name, json)] of format 2 files."""
    cv = Converter(panel_types, notes)
    cv.press_images = press_images(press_types)
    cv.drawing_parts = {}
    looks = {}
    for _, d in files:
        for lid, look in (d.get('definitions', {}).get('looks') or {}).items():
            looks[lid] = look
    known_types = set(shipped_types or ())

    def make_drawing(did, look):
        if did in cv.drawing_parts:
            return
        if did == 'rocker':
            cv.rocker_drawing(did, look)
            cv.drawing_parts[did] = (cv.drawings[did], [], {})
        else:
            cv.drawing_parts[did] = cv.drawing(did, look)

    def ensure(tid, make):
        if tid not in cv.types and tid not in known_types:
            cv.types[tid] = make()
        return tid

    # Shared looks: one drawing each, and a type of the same id.
    for lid, look in looks.items():
        make_drawing(lid, look)
        if lid == 'rocker':
            ensure('rocker', lambda: cv.base_type('rocker', look, 'rocker', press='rocker-2'))
            cv.types['rocker'].pop('latch', None)
            continue
        fits, _ = cv.fits_of(look)
        if [f for f in fits if f != 'sequence']:
            ensure(lid, lambda: cv.base_type(lid, look, lid))
        if 'sequence' in fits:
            sid = lid if 'sequence' in lid else f'{lid}-sequence'
            ensure(sid, lambda: cv.sequence_type(sid, look, lid))
    if 'push-square' in looks:
        ensure('push-button-sequence', lambda: cv.sequence_type('push-button-sequence', looks['push-square'], 'push-square',
                                                                SEQUENCE_STEPS, 'Push button (sequence)'))
    for steps in (1, 3, 4):
        tid = f'push-button-{steps}-sequence'
        if 'push-square' in looks:
            ensure(tid, lambda: cv.sequence_type(tid, looks['push-square'], 'push-square', steps,
                                                 f'Push button ({steps} sequence)'))

    # Children every widget of a type inherits: types of their own.
    inherited = {}
    for cid, c in children_defs.items():
        look = looks[c['use']]
        press = c.get('press') if isinstance(c.get('press'), str) else None
        if c.get('use') == 'rocker' and not press:
            ensure(cid, lambda: cv.base_type(cid, look, 'rocker', press='rocker-2',
                                             options=c.get('options'), size=c.get('size'), name=c.get('name')))
        else:
            ensure(cid, lambda: cv.base_type(cid, look, c['use'], press=press, options=c.get('options'),
                                             size=c.get('size'), name=c.get('name')))
        if cid not in looks and c['use'] != 'rocker':
            cv.types[cid]['fits'] = [f for f in c.get('fits', []) if f in FITS] or cv.types[cid]['fits']
        inherited[cid] = c
    # The rocker with a press type of its own is the same rocker.
    press_type_ids = {('rocker', 'rocker-2'): 'rocker', ('rocker', 'rocker-3'): 'rocker-3'}
    for (use, press), cid in [((c['use'], c.get('press')), cid) for cid, c in children_defs.items() if c.get('press')]:
        press_type_ids.setdefault((use, press), cid)

    widget_only = {}

    def type_for(use, press, w):
        if not press:
            return use
        tid = press_type_ids.get((use, press))
        if tid is None:
            suffix = {'latch': 'latching', 'single': 'momentary'}.get(press, press)
            tid = f'{use}-{suffix}'
            press_type_ids[(use, press)] = tid
        look = looks[use]
        if tid not in children_defs:
            # Format 2 offered a look with a press type only to the widgets that name it.
            data = data_id(w)
            if isinstance(data, str):
                widget_only.setdefault(tid, set()).add(data)
        if tid == 'rocker-3':
            ensure(tid, lambda: dict(cv.base_type(tid, look, use, press=press, name='Rocker, three way'),
                                     textBoxes=cv.boxes(look) + [rocker_word(2, 'left'), rocker_word(3, 'right')]))
        else:
            ensure(tid, lambda: cv.base_type(tid, look, use, press=press))
        return tid

    def rocker_word(n, side):
        return {'id': n, 'name': f'{side.capitalize()} side',
                'hint': f'The word on the {side} side; left empty, it names the position that side sets.',
                'role': 'label', 'font': 'theme', 'placed': 'drawing',
                'show': f'state.{side}.label', 'editable': {'text': True}}

    for rid in ('rocker', 'rocker-vertical'):
        if rid in cv.types:
            cv.types[rid]['textBoxes'] = cv.types[rid]['textBoxes'][:1] + [rocker_word(2, 'left'), rocker_word(3, 'right')]

    out_files = {}
    retire = []
    for fname, d in files:
        ws = file_widgets(d)
        if not ws:
            continue
        own_looks = d.get('definitions', {}).get('looks') or {}
        out_ws = {}
        for w in ws:
            wid = w['id']
            kind = w.get('type', '')
            for k in ('hold', 'inSeat', 'vehicle'):
                if k in w:
                    notes.append(f'{fname} {wid}: its {k} key was dropped; it is set on the action or data entry only')
            nw = {'name': w.get('name', wid)}
            nw['category'] = w.get('group') or 'Ship'
            if w.get('tip'):
                nw['tip'] = w['tip']
            did = data_id(w)
            seq = (w.get('data') or {}).get('sequence') if kind == 'sequence' and isinstance(w.get('data'), dict) else None
            if did is not None:
                nw['data'] = did
            nw['theme'] = 'default'
            types = {}
            choice_of = {}
            for cname, c in (w.get('looks') or {}).items():
                if cname == '*':
                    continue
                if not isinstance(c, dict):
                    continue
                for k in ('hold', 'inSeat'):
                    if k in c:
                        notes.append(f'{fname} {wid}.{cname}: its {k} key was dropped; it is set on the action only')
                press = c.get('press') if isinstance(c.get('press'), str) else None
                if c.get('type') in PRESS_STATES:
                    press = c['type']
                entry = {}
                if 'use' in c:
                    use = c['use']
                    if seq:
                        look = looks[use]
                        tid = use if 'sequence' in use else f'{use}-sequence'
                        ensure(tid, lambda: cv.sequence_type(tid, look, use))
                    elif press == 'single' and kind not in ('switch', 'mode'):
                        # A single press of the look on an action is the look's own press.
                        tid = use
                    else:
                        tid = type_for(use, press, w)
                    if use == 'rocker' and press in (None, 'rocker-2'):
                        tid = 'rocker-vertical' if (c.get('options') or {}).get('orientation') == 'vertical' else 'rocker'
                    base = cv.types.get(tid)
                    if c.get('size') and base and list(c['size']) != base['size']:
                        entry['size'] = list(c['size'])
                    opts = {k: v for k, v in (c.get('options') or {}).items()}
                    if use == 'rocker':
                        # The centre's words are never drawn: it only makes the rocker three way.
                        opts.pop('centre', None)
                        if opts.get('orientation') == 'vertical' and tid == 'rocker-vertical':
                            opts.pop('orientation')
                        if opts.get('orientation') == 'horizontal' and tid in ('rocker', 'rocker-3'):
                            opts.pop('orientation')
                    phrase = opts.pop('phrase', None)
                    if phrase is not None:
                        entry['options'] = {'phrase': phrase}
                    if opts:
                        entry.setdefault('options', {}).update(opts)
                    # The choice keeps format 2's title: its own name, else its look's.
                    title = c.get('name') or looks[use].get('name')
                    if title and title != (cv.types.get(tid) or {}).get('name'):
                        entry['name'] = title
                    if c.get('slot'):
                        entry['slot'] = c['slot']
                    look_boxes = box_numbers(looks[use])
                    for bid, b in (c.get('textBoxes') or {}).items():
                        n = look_boxes.get(bid)
                        if n is None:
                            continue
                        if 'text' in b:
                            entry.setdefault('text', {})[str(n)] = b['text']
                        elif 'value' in b:
                            entry.setdefault('show', {})[str(n)] = SHOW.get(b['value'], b['value'])
                else:
                    # An inline look: its drawing moves to types.json, as a type of its own.
                    tid = cname if cname not in looks and cname not in cv.types and cname not in known_types \
                        else f'{id_safe(wid)}-{cname}'
                    while tid in cv.types or tid in looks:
                        tid += '-2'
                    make_drawing(tid, c)
                    if seq:
                        cv.types[tid] = cv.sequence_type(tid, c, tid)
                    else:
                        t = cv.base_type(tid, c, tid, press=press)
                        if not t['fits']:
                            t['fits'] = [kind] if kind in FITS else ['panel'] if kind.startswith('panel:') else []
                            if kind.startswith('panel:'):
                                t['slots'] = copy.deepcopy(panel_types.get(kind, {}).get('slots'))
                        # Format 2 offered an inline look to its own widget only.
                        if did is not None and not isinstance(did, dict):
                            t.setdefault('needs', {})['of'] = [did]
                        cv.types[tid] = t
                    if c.get('slot'):
                        entry['slot'] = c['slot']
                # Its fill: what each state of the press type is given.
                fill = c.get('fill') or {}
                if fill:
                    states = {}
                    for slot, action in fill.items():
                        st = FILL_STATE.get(press, {}).get(slot, slot)
                        states[st] = {'action': action}
                        # Format 2 guarded a press type's fill (`press`), not a look's own (`type`).
                        if isinstance(c.get('press'), str):
                            states[st][FILL] = True
                    entry['states'] = states
                if seq:
                    entry['states'] = {'pressed': {'steps': sequences.get(seq, [])}}
                choice = cname if cname != tid else tid
                if choice in types:
                    choice = f'{cname}'
                if choice != tid:
                    entry = {'type': tid, **entry}
                types[choice] = entry
                choice_of[cname] = choice
                if cname != choice:
                    retire.append({'widget': wid, 'look': cname, 'type': choice})
            # The children every widget of its type inherits, written out: format 3 has no inheritance.
            for cid, c in inherited.items():
                if kind in c.get('fits', []) and cid not in types and not seq:
                    types[cid] = {}
            if '*' in (w.get('looks') or {}) or w.get('looks') is None:
                types['*'] = {}
            if seq:
                for tid in [t for t in types if t != '*']:
                    pass
            nw['types'] = types
            default = w.get('default')
            if default:
                nw['default'] = choice_of.get(default, default)
            out_ws[wid] = nw
            # A type a widget chooses by name fits that widget's kind, as its format 2 child did.
            wkind = 'panel' if kind.startswith('panel:') else kind
            for choice, entry in types.items():
                t = cv.types.get(entry.get('type', choice))
                if t is not None and t['kind'] == 'basic' and wkind in FITS | {'panel'} and wkind not in t['fits']:
                    if not entry.get('slot'):
                        t['fits'].append(wkind)
        out_files[fname] = {'format': 3, 'widgets': out_ws}
    for tid, of in widget_only.items():
        if tid in cv.types:
            cv.types[tid].setdefault('needs', {})['of'] = sorted(of)
    return cv, out_files, retire


# ------------------------------------------------------------------ sequences

def sequence_steps(steps):
    out = []
    for s in steps:
        k = s.get('kind')
        if k == 'action':
            out.append(s['action'])
        elif k == 'pause':
            out.append({'pause': s['seconds']})
        elif k == 'set':
            out.append({'set': f"{s['toggle']}.{s['to']}"})
        elif k == 'mode':
            out.append({'set': f"master_mode.{s['to'].lower()}"})
    return out


SHIPPED_SEQUENCES = {
    'flight_ready': [{'kind': 'action', 'action': 'v_flightready'}, {'kind': 'pause', 'seconds': 3},
                     {'kind': 'set', 'toggle': 'door_locks', 'to': 'on'}, {'kind': 'set', 'toggle': 'lights', 'to': 'on'}],
    'landing_prep': [{'kind': 'mode', 'to': 'SCM'}, {'kind': 'set', 'toggle': 'gear', 'to': 'on'},
                     {'kind': 'set', 'toggle': 'proximity', 'to': 'on'}, {'kind': 'set', 'toggle': 'lights', 'to': 'on'}],
    'combat_ready': [{'kind': 'mode', 'to': 'SCM'}, {'kind': 'set', 'toggle': 'power.shields', 'to': 'on'},
                     {'kind': 'set', 'toggle': 'power.weapons', 'to': 'on'}],
    'shutdown': [{'kind': 'set', 'toggle': 'lights', 'to': 'off'}],
}


def shipped_sequences():
    """The shipped sequence widgets' names and steps, by widget id."""
    out = {}
    for wid, w in load(repo_file('pages/format3/widgets/sequences.json'))['widgets'].items():
        choice = w['types'].get(w.get('default')) or next(iter(w['types'].values()))
        out[wid] = (w.get('name', wid), choice['states']['pressed']['steps'])
    return out


def convert_sequences_file(seqs, notes):
    """A player's sequences.json as a widgets file: each sequence a widget on the any-count
    sequence type, under its old id. A built-in left as shipped is dropped; an edited one is kept
    as seq.<id>.mine, as the shipped id is refused."""
    shipped = shipped_sequences()
    widgets = {}
    for s in seqs.get('sequences', []):
        if 'hold' in s:
            notes.append(f"sequences.json {s.get('id')}: its hold key was dropped; a sequence never holds")
        steps = sequence_steps(s.get('steps', []))
        wid, name, extra = f"seq.{s['id']}", s.get('name', s['id']), {}
        if wid in shipped:
            if (name, steps) == shipped[wid]:
                continue
            wid = f'{wid}.mine'
            if name == shipped[f"seq.{s['id']}"][0]:
                name += ' (yours)'
            extra = {'convertedFrom': s['id']}
            notes.append(f"sequences.json {s['id']}: your edited built-in is kept as {wid}")
        widgets[wid] = {
            'name': name, 'category': 'Sequences', 'theme': 'default',
            'tip': f"Runs {name}.", 'default': 'push-button-sequence', **extra,
            'types': {'push-button-sequence': {'states': {'pressed': {'steps': steps}}}}}
    return {'format': 3, 'widgets': widgets}


# ------------------------------------------------------------------ format 1 widget folders

# A format 1 bind's `as` as the field of its format 2 slot.
VALUE_FIELD = {'number': 'value', 'text': 'text', 'on': 'on', 'fraction': 'fraction', 'tone': 'tone',
               'scaled': 'scaled', 'scale': 'scale', 'lamp': 'lamp'}
MODE_FIELD = {'position': 'value', 'raw': 'raw', 'spooled': 'spooled', 'movingTo': 'movingTo'}
LIST_DATA = {'shieldFaces': 'shields.faces', 'countermeasures': 'countermeasures'}
# The app's own values (widgets::APP_VALUES), which actions.json does not list.
APP_KINDS = {'app.link': 'flag', 'app.in_ship': 'flag', 'app.sequence_running': 'flag',
             'app.recording': 'flag', 'actor.life': 'state'}
# Names, not formulas: never renamed.
F1_KEEP = {'type', 'id', 'name', 'anchor', 'icon', 'file'}
F1_DROP = {'$schema', 'format', 'id', 'version', 'copiedFrom', 'binds', 'name', 'tip', 'size'}
PICTURE = re.compile(r'^[a-z0-9-]{1,60}\.(png|webp)$')


def f1_rename(src, names):
    """A formula with its bound names renamed, never inside a quoted word."""
    parts = re.split(r"('[^']*')", src)
    pattern = re.compile(r'(?<![\w.-])([A-Za-z_]\w*)(?![\w(-])')
    return ''.join(p if p.startswith("'") else pattern.sub(lambda m: names.get(m.group(1), m.group(1)), p)
                   for p in parts)


def f1_walk(x, names, key=None):
    if key in F1_KEEP:
        return x
    if isinstance(x, str):
        return f1_rename(x, names)
    if isinstance(x, list):
        return [f1_walk(v, names, key) for v in x]
    if isinstance(x, dict):
        return {k: v if k in ('send', 'tables') else f1_walk(v, names, k) for k, v in x.items()}
    return x


def format1_as_format2(d, data_kinds, notes, where):
    """A format 1 widget.json as a format 2 file: one widget whose inline look is the file's
    drawing. Its binds become the slots of a panel of its own, its title the look's title box,
    and each press area sends what it sent: an action as written, or a position of its data."""
    wid = d['id']
    names = {'label': 'box.title'}
    data, slots = {}, {}

    def slot(name, of):
        kind = data_kinds.get(of)
        if kind is None:
            notes.append(f'{where}: {of} is not in actions.json; its slot {name} reads as a number')
            kind = 'number'
        data[name] = of
        slots[name] = kind if not slots else f'{kind}?'

    for n, b in (d.get('binds') or {}).items():
        if 'value' in b:
            slot(n, b['value'])
            names[n] = f"slot.{n}.{VALUE_FIELD[b.get('as', 'number')]}"
        elif 'mode' in b:
            slot(n, b['mode'])
            names[n] = f"slot.{n}.{MODE_FIELD[b['as']]}"
        elif 'list' in b:
            slot(n, LIST_DATA[b['list']])
            names[n] = f'slot.{n}.items'
    look = {'name': d['name'], 'tip': d.get('tip', ''), 'fits': [f'panel:{wid}'],
            'size': [d['size']['w'], d['size']['h']] if d.get('size') else [2, 2],
            'textBoxes': [{'id': 'title', 'name': 'Title', 'hint': "The tile's title.", 'title': True,
                           'text': d['name'], 'edit': {'text': True}}]}
    for k, v in d.items():
        if k not in F1_DROP:
            look[k] = f1_walk(v, names, k)
    for icon, files in list((look.get('icons') or {}).items()):
        notes.append(f'{where}: icon {icon} is drawn from SVG files, which format 3 does not read; '
                     f'it draws nothing until it names one of the app\'s icons')
        del look['icons'][icon]
    if look.get('icons') == {}:
        del look['icons']
    fill = {}
    for area in look.get('press') or []:
        send = area.get('send') or {}
        if 'action' in send:
            state = area['id'] if area['id'] not in ('on', 'off', 'next') else f"{area['id']}-press"
            area['send'] = {'set': state}
            fill[state] = send['action']
        elif 'state' in send:
            of = send['state']
            bound = next((n for n, b in (d.get('binds') or {}).items() if b.get('mode') == of), None)
            if bound is None:
                bound = id_safe(of).replace('-', '_')
                slot(bound, of)
            area['send'] = {'slot': bound, 'set': send['position']}
    if fill:
        look['fill'] = fill
    if len(data) == 1 and next(iter(data)) in ('state', 'value', 'action', 'list'):
        # A panel of one slot named so would read as that one data id.
        (n, of), = data.items()
        data, slots = {'reading': of}, {'reading': slots[n]}
        look = json.loads(json.dumps(look).replace(f'slot.{n}.', 'slot.reading.'))
    return {'format': 2,
            'definitions': {'types': {f'panel:{wid}': {'name': d['name'], 'slots': slots}}},
            'widget': {'id': wid, 'name': d['name'], 'group': 'Mine', 'tip': d.get('tip', ''),
                       'type': f'panel:{wid}', 'data': data, 'default': wid, 'looks': {wid: look}}}


def widget_folders(wdir, data_kinds, notes):
    """Each widgets/<folder>/widget.json, format 1 or 2, as (file name, format 2 json), with the
    pictures its folder holds."""
    out = []
    for folder in sorted(os.listdir(wdir)):
        path = os.path.join(wdir, folder, 'widget.json')
        if not os.path.isfile(path):
            continue
        d = load(path)
        where = f'widgets/{folder}/widget.json'
        if d.get('format') == 1:
            d = format1_as_format2(d, data_kinds, notes, where)
        elif d.get('format') != 2:
            notes.append(f'{where}: format {d.get("format")} is not format 1 or 2; left as it is')
            continue
        pictures = [n for n in sorted(os.listdir(os.path.join(wdir, folder))) if PICTURE.match(n)]
        out.append((folder, f'{id_safe(folder)}.json', d, pictures))
    return out


# ------------------------------------------------------------------ files

def load(path):
    with open(path, encoding='utf-8') as f:
        return json.load(f)


def dump(obj, path):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'w', encoding='utf-8', newline='\n') as f:
        json.dump(obj, f, indent=1, ensure_ascii=False)
        f.write('\n')


def merged(obj, have, rel):
    """`obj` added by id to the format 3 file `have` (None when there is none), and the clashes:
    an id already there with other contents. Theirs is kept, ours is added."""
    if have is None:
        return obj, []
    if have.get('format') != 3:
        return None, [f'{rel} is there and is not a format 3 file']
    clash = sorted(f'{rel}: {i}' for k, v in obj.items() if isinstance(v, dict)
                   for i, e in v.items() if i in have.get(k, {}) and have[k][i] != e)
    return {**have, **{k: {**have.get(k, {}), **v} if isinstance(v, dict) else v for k, v in obj.items()}}, clash


def dump_atomic(obj, path):
    tmp = path + '.convert-tmp'
    dump(obj, tmp)
    os.replace(tmp, path)


def format2_files(folder):
    files = []
    for name in sorted(os.listdir(folder)):
        if not name.endswith('.json'):
            continue
        d = load(os.path.join(folder, name))
        if d.get('format') == 2:
            files.append((name, d))
    return files


def looks_of(files):
    return {k: v for _, d in files for k, v in (d.get('definitions', {}).get('looks') or {}).items()}


def definitions(files):
    press, panels, children = {}, {}, {}
    for _, d in files:
        defs = d.get('definitions', {})
        for tid, t in (defs.get('types') or {}).items():
            (press if t.get('kind') == 'press' else panels)[tid] = t
        children.update(defs.get('children') or {})
    return press, panels, children


def retire_rows(retire_dir, look_map, type_ids):
    """The retire files with each row's look name as the widget's type choice it is now."""
    changed = {}
    for name in sorted(os.listdir(retire_dir)):
        if not name.endswith('.json'):
            continue
        d = load(os.path.join(retire_dir, name))
        for r in d.get('rows', []):
            to = look_map.get((r.get('widget'), r.get('to')))
            if to and to != r['to']:
                r['to'] = to
                changed[name] = d
    return changed


def shipped(args):
    repo = args.repo
    core = os.path.join(repo, 'crates/sc-core/src')
    notes = []
    groups = load(os.path.join(core, 'groups.json'))
    if os.path.exists(os.path.join(core, 'state/values.json')):
        acts = convert_actions(load(os.path.join(core, 'state/values.json')), load(os.path.join(core, 'engine/states.json')),
                               load(os.path.join(core, 'engine/actions.json')), load(os.path.join(core, 'engine/lists.json')),
                               groups)
    else:
        # The format 1 catalog is gone (it was converted once, at the change to format 3): actions.json is the
        # source now, and is kept as it is.
        acts = load(os.path.join(args.out, 'actions.json'))
    themes = convert_themes([load(os.path.join(repo, 'pages/themes', n))
                             for n in sorted(os.listdir(os.path.join(repo, 'pages/themes'))) if n.endswith('.json')])
    files = format2_files(os.path.join(repo, 'pages/widgets'))
    press, panels, children = definitions(files)
    seqs = {k: sequence_steps(v) for k, v in SHIPPED_SEQUENCES.items()}
    cv, out_files, retire = convert_widgets(files, press, panels, children, seqs, notes)
    set_forms(out_files, acts)
    # An action's widget file headed Actions sits under its game category, as format 2 showed it.
    for w in (w for f in out_files.values() for w in f['widgets'].values()):
        a = acts['actions'].get(w.get('data')) if isinstance(w.get('data'), str) else None
        if a and w.get('category') == 'Actions' and a.get('category'):
            w['category'] = a['category']
    out = args.out
    if os.path.isdir(os.path.join(out, 'widgets')):
        for n in os.listdir(os.path.join(out, 'widgets')):
            os.remove(os.path.join(out, 'widgets', n))
    dump(themes, os.path.join(out, 'themes.json'))
    dump(acts, os.path.join(out, 'actions.json'))
    dump({'format': 3, 'drawings': cv.drawings, 'types': cv.types}, os.path.join(out, 'types.json'))
    for fname, w in out_files.items():
        dump(w, os.path.join(out, 'widgets', fname.replace('widgets-', '').replace('widget-', '')))
    # A board saved with a sequence widget's look opens on that look's sequence type.
    for lid, look in sorted(looks_of(files).items()):
        if 'sequence' in (look.get('fits') or []):
            retire.append({'widget': '*', 'look': lid, 'type': lid if 'sequence' in lid else f'{lid}-sequence',
                           'for': 'sequence'})
    dump({'format': 3, 'rows': retire}, os.path.join(out, 'retire-types.json'))
    with open(args.inseat, 'w', encoding='utf-8', newline='\n') as f:
        f.write(in_seat_printout(acts))
    sys.stdout.write(in_seat_printout(acts))
    print(f'# {len(acts["actions"])} actions, {len(acts["data"])} data entries, {len(cv.drawings)} drawings, '
          f'{len(cv.types)} types, {sum(len(f["widgets"]) for f in out_files.values())} widgets in {len(out_files)} files, '
          f'{len(retire)} look rows', file=sys.stderr)
    for n in notes:
        print(f'# note: {n}', file=sys.stderr)


def player(args):
    """Works out every output first and checks it against what is there; only then writes them,
    and only once all are written moves the old files to format2-old/. A clash stops the run with
    the folder as it was."""
    folder = args.dir
    old = os.path.join(folder, 'format2-old')
    notes = []
    writes = {}      # rel -> format 3 json, merged into the file there
    copies = []      # (src, rel): pictures, never over one there
    moves = []       # rels moved to format2-old/ once everything is written
    sources = []     # the old files this run converts, for the messages

    cat = os.path.join(folder, 'catalog')
    old_catalog = [n for n in ('values.json', 'states.json', 'actions.json', 'lists.json')
                   if os.path.exists(os.path.join(cat, n))]
    acts = None
    if old_catalog:
        read = lambda n: load(os.path.join(cat, n)) if os.path.exists(os.path.join(cat, n)) else {}
        groups = read('groups.json') or load(repo_file('crates/sc-core/src/groups.json'))
        acts = convert_actions(read('values.json'), read('states.json'), read('actions.json'), read('lists.json'), groups)
        writes['actions.json'] = acts
        rels = [os.path.join('catalog', n) for n in old_catalog]
        moves += rels
        sources += rels
    # Themes: the files the player kept in themes/, and the ones the theme editor saved in
    # themes.json (a list under "schemaVersion"), which format 3's themes.json takes the place of.
    tdir = os.path.join(folder, 'themes')
    names = [n for n in sorted(os.listdir(tdir)) if n.endswith('.json')] if os.path.isdir(tdir) else []
    saved = [load(os.path.join(tdir, n)) for n in names]
    editor = os.path.join(folder, 'themes.json')
    if os.path.exists(editor):
        have = load(editor)
        if 'schemaVersion' in have and isinstance(have.get('themes'), list):
            saved += have['themes']
            moves.append('themes.json')
            sources.append('themes.json')
            notes.append(f"themes.json: the {len(have['themes'])} theme(s) the theme editor saved are in format 3's themes.json")
    if saved:
        # The shared list already has the shipped fonts; only the player's own are written.
        shipped_fonts = load(repo_file('pages/format3/themes.json'))['fonts']
        themes = convert_themes(saved, copy.deepcopy(shipped_fonts))
        themes['fonts'] = {k: v for k, v in themes['fonts'].items() if k not in shipped_fonts}
        writes['themes.json'] = themes
        rels = [os.path.join('themes', n) for n in names]
        moves += rels
        sources += rels
    # The player's format 3 widgets already there, by id.
    wdir = os.path.join(folder, 'widgets')
    theirs = {}
    for n in sorted(os.listdir(wdir)) if os.path.isdir(wdir) else []:
        f = os.path.join(wdir, n)
        if n.endswith('.json') and os.path.isfile(f):
            d = load(f)
            if d.get('format') == 3:
                for i in d.get('widgets', {}):
                    theirs[i] = os.path.join('widgets', n)
    # Widgets: the old files in widgets/, and any an earlier run moved to format2-old/widgets/
    # without converting them (no widget of theirs is there).
    odir = os.path.join(old, 'widgets')
    known = load(repo_file('pages/format3/actions.json'))
    for extra in (acts, load(os.path.join(folder, 'actions.json')) if os.path.exists(os.path.join(folder, 'actions.json')) else None):
        if extra:
            known['data'] = {**known['data'], **extra.get('data', {})}
            known['actions'] = {**known.get('actions', {}), **extra.get('actions', {})}
    data_kinds = {**APP_KINDS, **{k: e.get('dataKind', 'number') for k, e in known['data'].items()}}
    data_kinds.update({k: 'action' for k in known.get('actions', {})})
    live = format2_files(wdir) if os.path.isdir(wdir) else []
    live_folders = widget_folders(wdir, data_kinds, notes) if os.path.isdir(wdir) else []
    live_names = {f for f, _ in live} | {f for _, f, _, _ in live_folders}
    stranded = [(f, d) for f, d in (format2_files(odir) if os.path.isdir(odir) else []) if f not in live_names]
    stranded_folders = [x for x in (widget_folders(odir, data_kinds, []) if os.path.isdir(odir) else []) if x[1] not in live_names]
    files = live + [(f, d) for _, f, d, _ in live_folders] + stranded + [(f, d) for _, f, d, _ in stranded_folders]
    if files:
        shipped_files = format2_files(repo_file('pages/widgets'))
        press, panels, _ = definitions(shipped_files)
        mp, mpanels, _ = definitions(files)
        press.update(mp)
        panels.update(mpanels)
        shipped3 = load(repo_file('pages/format3/types.json'))
        # The shipped looks are read so a player's widget can use them; only the player's own
        # widgets, drawings and types are written.
        base = [(f'shipped:{n}', {'format': 2, 'definitions': d.get('definitions', {})}) for n, d in shipped_files]
        cv, out_files, _ = convert_widgets(base + files, press, panels, {}, {}, notes)
        set_forms(out_files, known)
        old_of = {f: os.path.join('format2-old', 'widgets', f) for f, _ in stranded}
        old_of.update({f: os.path.join('format2-old', 'widgets', n) for n, f, _, _ in stranded_folders})
        for fname, w in out_files.items():
            if fname.startswith('shipped:'):
                continue
            rel = os.path.join('widgets', fname)
            if fname in old_of:
                todo = {i: e for i, e in w['widgets'].items() if i not in theirs}
                if not todo:
                    continue
                w = {**w, 'widgets': todo}
                notes.append(f'{old_of[fname]}: an earlier run moved it there without converting it; converted now')
                sources.append(old_of[fname])
            writes[rel] = w
        types = {k: v for k, v in cv.types.items() if k not in shipped3['types']}
        drawings = {k: v for k, v in cv.drawings.items() if k not in shipped3['drawings']}
        if (types or drawings) and any(r.startswith('widgets') for r in writes):
            writes['types.json'] = {'format': 3, 'drawings': drawings, 'types': types}
        for fname, _ in live:
            moves.append(os.path.join('widgets', fname))
            sources.append(os.path.join('widgets', fname))
        # A folder's pictures go to images/ beside widgets/, where format 3 reads them.
        for src_dir, group in ((wdir, live_folders), (odir, stranded_folders)):
            for name, fname, _, pictures in group:
                if group is stranded_folders and os.path.join('widgets', fname) not in writes:
                    continue
                for pic in pictures:
                    copies.append((os.path.join(src_dir, name, pic), os.path.join('images', pic)))
                if group is live_folders:
                    moves.append(os.path.join('widgets', name))
                    sources.append(os.path.join('widgets', name))
    seq = os.path.join(folder, 'sequences.json')
    if os.path.exists(seq):
        writes[os.path.join('widgets', 'sequences.json')] = convert_sequences_file(load(seq), notes)
        moves.append('sequences.json')
        sources.append('sequences.json')

    # Check everything before anything is written.
    clashes, out = [], {}
    for rel, obj in writes.items():
        path = os.path.join(folder, rel)
        have = load(path) if os.path.exists(path) and rel not in moves else None
        out[rel], c = merged(obj, have, rel)
        clashes += c
        if rel.startswith('widgets'):
            clashes += [f'{rel}: {i} is already a widget of yours in {theirs[i]}'
                        for i in obj.get('widgets', {}) if theirs.get(i, rel) != rel]
    clashes += [f'format2-old/{m} is already there from an earlier run' for m in moves
                if os.path.exists(os.path.join(old, m))]
    if clashes:
        sys.exit('convert-format3.py: stopped before writing anything:\n' +
                 ''.join(f'  {c}\n' for c in clashes) +
                 'Nothing was converted, written or moved, so your folder is as it was. Not converted: ' +
                 (', '.join(sources) or 'nothing') +
                 '. Rename yours (or move the format2-old/ one aside) and run this again.')

    def stop(e, done, todo, what):
        sys.exit(f'convert-format3.py: {e}\n{what}\n  written: {", ".join(done) or "nothing"}\n'
                 f'  not written: {", ".join(todo) or "nothing"}\n'
                 'Your old files are where they were, except those named moved above. Fix the cause and run this again.')

    # A theme editor's themes.json is in the way of the one written in its place: it moves first.
    if 'themes.json' in moves and 'themes.json' in out:
        os.makedirs(old, exist_ok=True)
        shutil.move(editor, os.path.join(old, 'themes.json'))
        moves.remove('themes.json')
        print('# moved themes.json to format2-old/', file=sys.stderr)
    done = []
    for rel, obj in out.items():
        try:
            os.makedirs(os.path.dirname(os.path.join(folder, rel)) or folder, exist_ok=True)
            dump_atomic(obj, os.path.join(folder, rel))
        except OSError as e:
            stop(e, done, [r for r in out if r not in done], 'Some files were written, and no old file was moved:')
        done.append(rel)
    for src, rel in copies:
        dst = os.path.join(folder, rel)
        if os.path.exists(dst):
            notes.append(f'{rel} is already there; kept the one there')
            continue
        os.makedirs(os.path.dirname(dst), exist_ok=True)
        shutil.copy2(src, dst)
    moved = []
    for m in moves:
        try:
            os.makedirs(os.path.dirname(os.path.join(old, m)), exist_ok=True)
            shutil.move(os.path.join(folder, m), os.path.join(old, m))
        except OSError as e:
            stop(e, moved, [x for x in moves if x not in moved],
                 f'Everything converted was written ({", ".join(done)}); these old files were moved to format2-old/, the rest not:')
        moved.append(m)
        print(f'# moved {m} to format2-old/', file=sys.stderr)
    if acts is not None:
        sys.stdout.write(in_seat_printout(acts))
    for n in notes:
        print(f'# note: {n}', file=sys.stderr)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest='what', required=True)
    s = sub.add_parser('shipped')
    s.add_argument('--repo', default=REPO)
    s.add_argument('--out', default=os.path.join(REPO, 'pages/format3'))
    s.add_argument('--inseat', default=os.path.join(REPO, 'tools/convert-format3-inseat.tsv'),
                   help='where the inSeat printout is written, beside printing it')
    pl = sub.add_parser('player')
    pl.add_argument('dir')
    args = p.parse_args()
    {'shipped': shipped, 'player': player}[args.what](args)


if __name__ == '__main__':
    main()
