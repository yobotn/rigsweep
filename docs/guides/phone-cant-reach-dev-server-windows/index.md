# Your phone can't reach your dev server on Windows

> Why a phone or second PC can't open a dev server running on Windows (localhost-only bind, Windows Firewall, a Public network, Next.js allowedDevOrigins, WSL 2), the fix for each, and how to close it again.

8 December 2026

**A phone or a second PC can't open a dev server on Windows for one of three reasons: the server listens on localhost only, Windows Firewall has no rule for its port, or the network is set to Public.** Start the server with its host flag (for example `vite --host`), open `http://<the PC's Wi-Fi address>:<port>` on the phone, and allow that one port for Private networks. Then check the framework: Next.js and Django refuse addresses they don't know.

## 1. Find the address to type on the phone

`localhost` on the phone is the phone. You need the PC's address on the network the phone is on:

```
ipconfig
```

Use the `IPv4 Address` under **Wireless LAN adapter Wi-Fi** (or **Ethernet adapter Ethernet**), for example `192.168.1.23`. Skip the `vEthernet (WSL)` and `vEthernet (Default Switch)` adapters: they are virtual networks inside the PC, and no phone can reach them. In PowerShell:

```
Get-NetIPAddress -AddressFamily IPv4 | Where-Object InterfaceAlias -notmatch 'vEthernet|Loopback' | Select-Object InterfaceAlias, IPAddress
```

The phone has to be on the same network: the same Wi-Fi, not mobile data and not the router's guest network.

## 2. Check that the server listens on every address

```
Get-NetTCPConnection -LocalPort 5173 -State Listen | Select-Object LocalAddress, LocalPort, OwningProcess
```

We started two small Node servers to show the difference, one on `127.0.0.1` and one on `0.0.0.0`:

```
LocalAddress LocalPort OwningProcess
------------ --------- -------------
0.0.0.0           5174         16372
127.0.0.1         5173         31036
```

`0.0.0.0` or `::` means every address: other devices can connect. `127.0.0.1` or `::1` means this PC only, and no firewall rule changes that. Most dev servers start on localhost on purpose. These are the flags that change it:

| Framework | Default | Listen on every address |
| --- | --- | --- |
| Vite (also SvelteKit and most React/Vue templates) | localhost | `vite --host`, or `server.host: true` in `vite.config` |
| Next.js | every address | Nothing to change. See [step 4](#frameworks) for `allowedDevOrigins` |
| Angular | localhost | `ng serve --host 0.0.0.0` |
| Astro | localhost | `astro dev --host` |
| Nuxt | localhost | `nuxt dev --public` |
| Django | 127.0.0.1:8000 | `python manage.py runserver 0.0.0.0:8000` |
| Flask | this PC only | `flask run --host=0.0.0.0` |
| Rails | localhost | `rails server -b 0.0.0.0` |
| ASP.NET Core | localhost | `dotnet run --urls "http://0.0.0.0:5000"` |
| Expo | the local network already | Nothing to change |

When the server starts from an npm script, pass the flag through npm with `--`: `npm run dev -- --host`.

## 3. Let it through Windows Firewall

### Is the network Public or Private?

```
Get-NetConnectionProfile | Select-Object InterfaceAlias, Name, NetworkCategory
```

Windows treats a network you joined as Public until you say otherwise, and rules for Private networks don't apply on a Public one. On the PC we wrote this on, the Wi-Fi was set to Public. If this is your own network, set it to Private in **Settings → Network & internet → Wi-Fi → (your network) → Network profile type**, or as administrator:

```
Set-NetConnectionProfile -InterfaceAlias "Wi-Fi" -NetworkCategory Private
```

Only do this on a network you trust. Café, hotel and conference Wi-Fi stay Public.

### Open one port, for Private networks only

As administrator:

```
New-NetFirewallRule -DisplayName "Dev server 5173" -Direction Inbound -Protocol TCP -LocalPort 5173 -Action Allow -Profile Private -RemoteAddress LocalSubnet
```

`-RemoteAddress LocalSubnet` lets in only devices on your own network. Remove the rule when you're done:

```
Remove-NetFirewallRule -DisplayName "Dev server 5173"
```

### Block rules win

The first time a program listens, Windows asks whether to allow it. Clicking **Cancel** on that prompt creates Block rules for the program, usually one for TCP and one for UDP. A Block rule beats every Allow rule, so your new port rule changes nothing. List Block rules for Node:

```
Get-NetFirewallApplicationFilter | Where-Object Program -match 'node\.exe$' | Get-NetFirewallRule | Where-Object { $_.Action -eq 'Block' -and $_.Enabled -eq 'True' } | Select-Object DisplayName, Profile
```

To turn them off, run the same command as administrator with `| Disable-NetFirewallRule` in place of the last `Select-Object`. Don't disable them by name: the prompt gives every rule for a program the same name, Allow and Block alike. On our test PC, 8 rules were called `node.exe` and 10 `Node.js JavaScript Runtime`. Use `python\.exe$` for Python servers.

### The opposite problem: Allow rules on Public networks

```
Get-NetFirewallApplicationFilter | Where-Object Program -match 'node\.exe$' | Get-NetFirewallRule | Where-Object { $_.Action -eq 'Allow' -and $_.Enabled -eq 'True' -and $_.Direction -eq 'Inbound' } | Select-Object DisplayName, Profile
```

On our test PC, node.exe had 12 enabled inbound Allow rules that also covered Public networks, each for every port. With rules like these, any dev server Node starts with `--host` is open to everyone on a café Wi-Fi. To narrow them to Private, end the command with `| Set-NetFirewallRule -Profile Private` in place of `Select-Object`, as administrator, or delete the ones you don't need.

## 4. The page loads but something still refuses the phone

- **Next.js:** the dev server blocks cross-origin requests to its dev-only assets and endpoints unless the address is listed. Next.js 15 only warned about it. Add the PC's address to `next.config`: `allowedDevOrigins: ['192.168.1.23']`.
- **Django:** with `DEBUG = True` and an empty `ALLOWED_HOSTS`, only `localhost`, `127.0.0.1` and `[::1]` are accepted. The phone gets a 400 until you add `'192.168.1.23'` to `ALLOWED_HOSTS`.
- **Vite:** IP addresses are allowed. A host name such as `mypc.local` has to be in `server.allowedHosts`.
- **URLs in `.env`:** a value such as `NEXTAUTH_URL=http://localhost:3000` or an API base URL on localhost sends the phone to its own localhost. Sign-in redirects break first. Use the PC's address while you test.

## 5. WSL 2 and Docker

WSL 2 in its default NAT mode has its own virtual network, so the phone can't reach a server inside it through the Windows address. Forward the port from Windows to WSL as administrator (get WSL's address with `wsl hostname -I`):

```
netsh interface portproxy add v4tov4 listenport=5173 listenaddress=0.0.0.0 connectport=5173 connectaddress=<WSL address>
```

You still need the firewall rule from step 3, and the WSL address changes after a restart. Remove the forward with `netsh interface portproxy delete v4tov4 listenport=5173 listenaddress=0.0.0.0`. On Windows 11 22H2 and later, mirrored networking (`networkingMode=mirrored` under `[wsl2]` in `%USERPROFILE%\.wslconfig`) makes WSL reachable from the network directly. Inbound traffic then also needs a Hyper-V firewall rule:

```
New-NetFirewallHyperVRule -Name "WSL dev 5173" -DisplayName "WSL dev 5173" -Direction Inbound -VMCreatorId '{40E0AC32-46A5-438A-A0B2-2B479E8F2E90}' -Protocol TCP -LocalPorts 5173
```

In Docker, `-p 3000:3000` already publishes on every address of the PC. To keep a container to this PC only, use `-p 127.0.0.1:3000:3000`.

## 6. Still nothing?

- Guest networks and some office Wi-Fi isolate clients, so devices on them can't see each other at all. Try your main network, or the phone's hotspot with the PC joined to it.
- A VPN on the PC can route or block local traffic. Many have a setting to allow LAN access. Try with the VPN off to find out.
- Type `http://` in full on the phone, unless the dev server really serves HTTPS.

## Close it again

Remove the port rule when you're done, and set the network back to Public if it isn't one you control. Never open debugger ports such as `9229` (Node inspector) or `9222` (Chrome remote debugging): anyone who reaches them can run code on your PC. Flask's debugger is the same kind of risk: its docs warn that it lets people run Python code on your computer. Use `--host=0.0.0.0` with debug mode only on a network you trust.

## How RigSweep helps

[RigSweep](https://rigsweep.com/)'s **This PC → Dev network** page runs the checks above for each dev server on the PC. It shows the address to type (Wi-Fi, Ethernet or Tailscale, with virtual adapters left out) and whether the server listens on localhost only, with the flag for its framework. It reads Windows Firewall for the network's Public or Private type, a rule for the port and Block rules for the program, and it checks `allowedDevOrigins` and `.env` keys that point at localhost.

It can make three changes, each after a confirmation, logged to History and undoable:

- Open the port with one rule, `RigSweep-LAN-TCP-<port>`: TCP, Private and Domain networks, local subnet only. It closes after 1 or 8 hours, or when the server stops, or stays open until you close it. RigSweep has to be running to close it: if its time runs out while RigSweep is closed, the rule closes within a minute of the next start.
- Turn off the Block rules that stop the server's program.
- Set a Public network to Private.

It never changes project files. `rigsweep --lan 5173` on the command line and the `lan_check` MCP tool give your coding agent the same report, read-only, so the agent can fix the start command or config itself. Firewall changes stay with you, in the app.

![RigSweep Dev network page: the PC's Wi-Fi and Tailscale addresses, dev servers on ports 3000, 5173 and 8000 marked every address or localhost only, and a port RigSweep opened that closes in 45 minutes](https://rigsweep.com/screenshots/devnet.png)

See also: [Port 3000 is already in use on Windows](https://rigsweep.com/guides/port-already-in-use-windows/). [Download RigSweep](https://github.com/yobotn/rigsweep/releases/latest) (free, MIT).

## FAQ

### Why can't my phone open localhost:3000?

On the phone, localhost is the phone itself. Use the Windows PC's Wi-Fi or Ethernet address instead, for example `http://192.168.1.23:3000`. `ipconfig` shows it as the IPv4 Address of the Wi-Fi adapter.

### How do I make my dev server reachable on the local network?

Start it so it listens on every address (`vite --host`, `ng serve --host 0.0.0.0`, `python manage.py runserver 0.0.0.0:8000`), allow its port in Windows Firewall for Private networks only, and check that the network is set to Private.

### Why does it still fail after I allowed the port?

Check the network category with `Get-NetConnectionProfile`: a rule for Private networks does nothing while the Wi-Fi is set to Public. Also look for Block rules for node.exe or python.exe, which Windows creates when someone clicks Cancel on its firewall prompt. A Block rule wins over every Allow rule.

### Is it safe to open a dev server to the network?

Yes on a home or office network you trust, for as long as you test, with a rule limited to one port, Private networks and the local subnet. Don't do it on public Wi-Fi or for debugger ports such as 9229 or 9222, and remove the rule when you are done.
