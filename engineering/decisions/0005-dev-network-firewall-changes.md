# 0005: Dev network changes Windows Firewall and the network category

- **Status:** accepted
- **Date:** 2026-12-01
- **Deciders:** @yobotn

## Context

Developers open a dev server on a phone or a second PC to test it. That takes five things going right, and
people find them by trial and error: the right address (Wi-Fi, not the WSL or Hyper-V adapter), a server that
listens on every address instead of localhost, a Windows Firewall rule, a network set to Private (rules for
Private networks don't apply on a Public one, and Windows' own "allow access" prompt leaves Block rules behind
when someone clicks Cancel), and framework settings (Next.js `allowedDevOrigins`, `.env` URLs on localhost).
The firewall step is usually done with `netsh` or `New-NetFirewallRule` in an admin shell, and the rule stays
open for good.

RigSweep already runs elevated, knows every listening port and its process, and has the confirm / back up /
undo pattern for system changes. Firewall rules and the network category are new kinds of change, though.

## Decision

A **Dev network** page (This PC group) and a read-only **`lan_check`** MCP tool / `--lan <port>` command.

- The check reads only: adapters (IP Helper), sockets, the process and its parents, `package.json`,
  `next.config.*` and `.env*` key names in the project folder (values are never read into the result),
  and the firewall through its COM interface (`HNetCfg.FwPolicy2`; read-only, works without admin, about
  2 s instead of 10 s with the NetSecurity cmdlets).
- The app can make three changes, each after a confirmation dialog, logged to History, and undoable:
  1. **Open a port**: one inbound TCP Allow rule, `RigSweep-LAN-TCP-<port>`, group `RigSweep`, profiles
     Private + Domain only, remote addresses `LocalSubnet` (plus `100.64.0.0/10` when Tailscale is up),
     ports 1024 and above only. It closes on its own after 1 or 8 hours or when nothing listens on the
     port any more (checked twice, so a dev server reloading itself is no stop), or stays until closed. A background check runs every minute only while such a
     rule exists. Rules found in the group but unknown to the database are adopted as "stays open".
  2. **Turn off Block rules** that stop the server's program on the current network (the backend checks the port
     again and matches rule name, program path, ports and TCP); undo turns only those on again.
  3. **Set a Public network to Private**; undo sets it back to Public.
     Both act only while the adapter is on that same network (matched by name, never by wildcard). The dialog says to do this only on
     trusted networks.
- Project files are never changed. The fixes there go to the user's coding agent: a "Copy for your AI"
  prompt and the MCP tool both say firewall changes are made by the user in the app.
- No firewall change over MCP or the CLI: they run without admin rights and are agent-controlled.

## Consequences

- RigSweep can now widen what reaches the PC from the local network. The limits above (Private only, local
  subnet, one TCP port, unprivileged ports, auto-close) keep that to what the user asked for; the threat
  model has a row for it.
- A rule opened while RigSweep is then closed stays open until RigSweep starts again; the dialog says so.
- The uninstaller removes RigSweep's rule group. Block rules it turned off and networks it set to Private stay
  as the user left them (undo them in the app first).
- COM doesn't expose package, service-SID or interface conditions of a rule, so a rule for "every program
  on every port" is not counted as letting a server in (those are Store-app or single-adapter rules).

## Challenge log

- *"Allow Public networks too, for the café?"* No: that is exactly where other people are on the network.
  The user sets a trusted network to Private instead, with a warning in the dialog.
- *"Let the agent open the port over MCP?"* No: an agent that can open firewall ports is the kind of
  exposure this page is meant to catch. Agents get the diagnosis, people make the change.
