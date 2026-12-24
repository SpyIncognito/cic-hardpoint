# Peer to peer: host or join a fleet

No server needed: one player hosts a fleet from their own Hardpoint, and friends join with the
host's invite. Everyone sees everyone's card, each with only the fields its sender chose. There
are no units or roles. Each player sorts the cards into groups of their own, in their own panel.

The host's only powers are moderation: Remove, Kick and a new code.

Ship crew sharing works in a peer-to-peer session: a ship's owner picks a crew from the people
in the session, and only the crew get the ship's cargo grid, contracts and route. It also works
in a CIC event when the relay offers it. See [Shared ships](#shared-ships-share-only-with-your-crew).

The contract board (**Share to CIC** and **Contracts on CIC**) is for CIC events only. In a
peer-to-peer session the **Share to CIC** button is greyed and says "Needs a CIC server".

## Host a fleet

Hosting runs on the game PC itself (not from a companion).

1. Open the fleet panel (**Fleet** in the top bar) and press **Host**.
2. Enter **Your handle** (1 to 40 characters). Leave **Port** at 47522 unless you need another
   (1024 to 65535).
3. Press **Start hosting**. Hosting leaves any other fleet you are connected to.
4. The first time, Windows asks to allow Hardpoint through the firewall. Allow it on **private**
   networks and leave public unticked.

![The Hosting panel with four demo members](../screenshots/p2p-hosting.png)

The Hosting panel then shows:

- "Hosting on port 47522 as <handle>, N of 64 members", and your key's fingerprint. Joiners see
  that fingerprint before they share anything.
- **Invite**: the code, and the invite for players **On your network** with **Copy invite**.
- **Public address or DNS name (optional)** for players outside your network (below).
- **Members**, each with **Remove** and **Kick**, and **Banned** if you have banned anyone.
- **Stop hosting**: ends the session; members are told and dropped.

Send the invite to your friends over a private channel. It looks like
`cic://192.0.2.20:47522?key=...&code=Q7mK-2xPa-Lr9T-c4Wd&name=...`.

The session lasts while your Hardpoint stays open. After a restart, players need a new invite
(bans are kept).

## Players outside your network

On your own network, players use the LAN invite. For anyone else, either:

- **Forward the port.** On your router, forward TCP port 47522 (or the port you chose) to this
  PC. Hardpoint does not open router ports itself. Then type your public address or a DNS name
  under **Public address or DNS name** and press **Use this address**. Copy the invite under
  **From outside your network** with **Copy public invite**.
- **Use a VPN** to your network, and give them the LAN invite.

What protects a host that is open to the internet: TLS 1.3, your pinned fleet key, the 95-bit
code, and limits on how fast and how many can try. Ten wrong codes from one address in ten
minutes lock that address out for a while. There is no address filter, since your friends may be
anywhere.

## New code, Remove, Kick and bans

| Button | When to use it | What happens |
|---|---|---|
| **New code** | An invite went further than you meant | The old invite stops working at once. Members already in stay |
| **Remove** | A bad connection | They drop and can join again with the current invite |
| **Kick** | A bad player | They drop, their fleet key is banned, and the code changes so the invite they had is dead. Members already in stay |
| **Lift** (under **Banned**) | You want to let a banned player back | Their key may join again with the current invite |

Bans follow the player's fleet key, not their handle. They outlast the session and a restart of
your Hardpoint, until you lift them. Share the new invite with the members you want to keep
after a Kick or a New code; members already connected do not need it.

## Join a friend's fleet

1. Open the fleet panel and press **Join a fleet**.
2. Paste the invite into **Connection code or invite**. Hardpoint shows who you are joining:
   "Hosted by <handle> at <address>, key <fingerprint>". Hardpoint connects only if that host
   proves this key. Check the fingerprint with your friend if in doubt.
3. Read **Who sees your card**: the host, who reads every card that passes, and every member of
   this fleet. Each sees only the fields you send.
4. Press **See it first** to see your card as it would leave your PC, and **What I send** to
   change it (see [Fleet with CIC](Fleet-CIC.md#what-you-share); it works the same here).
5. Enter **Your handle** and press **Join**.

![The join screen naming the host, with the card preview](../screenshots/fleet-join-p2p.png)

If someone in the fleet already has your handle, Hardpoint gives you the handle with `-2` (or
`-3`, and so on) and shows the one you got.

If your connection drops, Hardpoint rejoins by your fleet key, even after the host makes a new
code. If the host's Hardpoint restarted, you need a new invite from them.

## Share any value

Besides the fixed card fields, you can share any value whose entry in `actions.json` says
`"shareable": true`. This works peer to peer, between players on Hardpoint 0.4.2.

**Sending.**

1. Press **What I send** in the fleet panel.
2. Under **Other values**, tick the values you want to send. Each one lists by its name.
3. Nothing in **Other values** is sent until you tick it. A value whose entry says
   `"shareable": false` is not listed, and a value you ticked is no longer sent once its entry
   says `false`.

Only the value travels: a number, true or false, or a short text, never its name or unit. A card
carries up to 96 such values; What I send says how many you have ticked. A value you add in your
own `actions.json` is not shareable unless its entry says `"shareable": true`
([Making widgets](Making-widgets.md#the-shareable-key)).

As shipped, **Other values** lists nothing. Every value Hardpoint ships as shareable is already a
fixed card field, and the rest, such as heart rate, ship as not shareable. To share one, mark it
shareable in your own `actions.json`. This puts heart rate and body temperature in the list:

```json
{ "format": 3, "data": { "actor.heart_rate": { "shareable": true },
                         "actor.body_temperature": { "shareable": true } } }
```

![What I send with Other values: Heart rate ticked, with "This fleet can't show it yet", and Body temperature](../screenshots/fleet-consent.png)

Beside a ticked value, What I send says "Nobody here has this one yet" while no one in the fleet
takes it, and "This fleet can't show it yet" when the fleet cannot carry such values.

**Receiving.** A crewmate's value reaches you only when your own `actions.json` defines a value with the
same id. Defining it is how you say you want it, and your definition gives its name and unit.
Every value Hardpoint ships is defined already; a value a crewmate added in their own `actions.json` needs
the same entry in yours. Your own `"shareable"` is about what you send, never what you receive. A
value you do not define is dropped when it arrives.

**Showing it.** In edit mode, select a widget that shows that value and set **Reads** in its pane
to the crewmate. The tile then shows their value, and its title names them. Reads is offered only
on a widget whose type shows values: a value, or a panel whose every slot is a value, such as
Body or Fuel, or a type that draws one value, such as Shields' Level readout. It is never offered
on a switch, mode, action or list, or on a type with a control that sends an action. A tile that reads a crewmate cannot be pressed.

Reads also works in a CIC event, for the fixed card fields: ship name, class, mode, shields,
hull, fuel, quantum, crew role, seat, health, oxygen, speed and altitude. The crewmate must send
the field, and your role in the event must let you see it. Other values never go through CIC.

![Shields as Level readout and Level bar reading a crewmate named Rook, beside this ship's own Shields greyed with NOT ON SHIP](../screenshots/fleet-reads-crewmate.png)

The **Load report** says how many values crewmates can send you: up to 96, your own values first.

## Your own groups

In a peer-to-peer fleet the host sends no units, so every player (the host too) groups the cards
in their own panel. Nothing about your groups is sent to anyone.

1. Press **+ Group** in the fleet panel and name it.
2. Drag cards into the group ("Drag cards here" shows in an empty one).
3. Use the arrows to move a group up or down, **Rename** to rename it, the chevron to collapse it,
   and the remove button to delete it (its members go back to Ungrouped).

![The fleet panel in a peer-to-peer session with two groups of your own](../screenshots/p2p-groups.png)

Up to 20 groups, each with up to 64 members. **Card fields** chooses what the cards show, and
**Admiral view** condenses the groups to one row per member. The Fleet tab shows your groups as
units on a board too (see [Fleet with CIC](Fleet-CIC.md#the-fleet-tab)); there is one Fleet tab
layout for all peer-to-peer sessions. In its starter layout each member card takes the rows it
needs.

A player the host removes or kicks drops out of everyone's panel at once.

## Shared ships: share only with your crew

A pilot can open a shared ship for cargo and pick its crew from the players in the session.
Only that crew gets the ship's grid, contracts and route. Other players in the session, and the
host when the host is not on the crew, get nothing from it: the ship's data is encrypted to
each crew member before it leaves your PC, and the host only passes it on.

- The pilot who opens the ship adds and removes crew. Anyone on the crew can leave.
- A player added gets the ship as it is now.
- When someone leaves or is removed, their contracts and boxes stay on the ship, marked with
  their name, until they or the ship's owner take them off. Their own ledger keeps their copy.
- Several shared ships can run in one session, each with its own crew.
- Nothing is kept after the session: shared ships go when you leave the fleet or the host stops.

Ship sharing works in a peer-to-peer session, and in a CIC event when the relay runs CIC 0.3.1
or later (an older relay says it needs an update). A player on Hardpoint 0.1.1
cannot be added to a crew, and a host on 0.1.1 cannot carry ship sharing. Full steps:
[Ship crew](Ship-crew.md).

## Limits

- Up to 64 members, the host included.
- A shared ship's crew: up to 16 people, its owner included; up to 8 shared ships at once.
- No automatic router setup (UPnP): forward the port by hand, or use a VPN.
- Refusals and their hints: [Troubleshooting](Troubleshooting.md#peer-to-peer-refusals).
