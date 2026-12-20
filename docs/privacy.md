# VMAnyware privacy policy

Last updated: 21 December 2026

VMAnyware is a client for a Proxmox VE server that you run yourself. It has no
account system and no servers of its own.

## What the app collects

Nothing is sent to the developers of VMAnyware. The app contains no analytics,
advertising, tracking or crash-reporting code, and it does not share data with
third parties.

## What the app connects to

The app only connects to addresses you enter or select:

- your Proxmox VE server, over HTTPS, using the API token you provide;
- your own virtual machines, over SSH, when you open a terminal.

The setup guide shows commands that you copy and run on your Proxmox server
yourself. The app does not run them and does not contact any other service.

## What stays on your device

- The Proxmox address, token ID and, if you choose to save it, the token secret.
  The secret is kept in the system Keychain.
- The device's SSH key, encrypted with the passphrase you choose. If you choose
  to save the passphrase, it is kept in the system Keychain.
- Trusted SSH host keys, environment definitions, the values you enter in the
  setup guide, and a history of the actions the app asked your server to perform.

Deleting the app removes this data from the device. Data on your Proxmox server
and in your virtual machines is yours and is managed from your server.

## Local network

On iPhone and iPad, the app asks for local network access so that it can reach
a Proxmox server or virtual machine on your network.

## Children

The app is a technical administration tool and is not directed at children.

## Changes and contact

Changes to this policy are published at this address. For questions, open an
issue at <https://github.com/devutils-org/VMAnyware/issues>.
