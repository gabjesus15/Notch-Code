# A second PC

The **remote** tab connects to another Windows PC on your network to send it files, share copy and paste, and see and control
its screen. Everything travels over SSH, so there are no open ports besides the SSH one and no server in between.

On the other PC there is a small program, `notch-remote.exe`. It isn't a service: it starts when you use something and closes
when you stop. With the clipboard switch on, it stays open while both PCs are connected.

## Set it up

You do this once. You need to be able to sign in to both PCs.

**1. SSH from this PC to the other one, with a key.** On the *other* PC, in PowerShell as administrator:

```powershell
Add-WindowsCapability -Online -Name OpenSSH.Server~~~~0.0.1.0
Set-Service sshd -StartupType Automatic
Start-Service sshd
```

Then add your public key there, and an alias here in `~\.ssh\config`:

```
Host laptop
    HostName MY-LAPTOP
    User me
```

Microsoft explains [the keys step by step](https://learn.microsoft.com/windows-server/administration/openssh/openssh_keymanagement);
note that for administrators the file is a different one. It is ready when this prints the other PC's name without asking for
anything:

```powershell
ssh laptop hostname
```

**2. Install `notch-remote.exe` there.** Copy it together with `scripts\install-remote.ps1` to the other PC and run, signed in
as the same user you connect with:

```powershell
powershell -ExecutionPolicy Bypass -File install-remote.ps1 -Inbox "\\MAIN-PC\Share\From laptop"
```

It copies the program to `%LOCALAPPDATA%\Notch`, creates two scheduled tasks with no schedule (that is how a program started
over SSH gets to see your desktop), and adds **Notch** to the right-click **Send to** menu. `-Inbox` is a folder of *this* PC,
shared on the network, where that menu leaves files; without it, the menu isn't added. `-Uninstall` removes everything.

**3. Add it to `config.json`** on this PC:

```json
"remote": {
  "ssh": "laptop",
  "name": "Laptop",
  "rdp": "MY-LAPTOP",
  "inbox": "C:\\Share\\From laptop"
}
```

- `ssh`: the alias. The only one required.
- `name`: what you call it.
- `rdp`: its name, to add a **Full screen** button that opens Windows' Remote Desktop. The other PC needs Windows Pro for that.
- `inbox`: the same folder as `-Inbox`, with its local path. The notch announces what arrives.

## Good to know

- Files go to the other PC's **Downloads\Notch**. They never overwrite: a repeated name gets a number. If the connection drops
  halfway, it continues where it left off.
- Someone has to be signed in on the other PC to see its screen or share the clipboard. It can't show the lock screen or
  administrator prompts; for that, use **Full screen**.
- The screen turns off when you close the notch, and after five minutes without use.
- The clipboard shares text and images, not files. It skips what password managers mark as private, and waits while you play.
- Closing the other PC's lid or letting it sleep cuts everything, as expected.
