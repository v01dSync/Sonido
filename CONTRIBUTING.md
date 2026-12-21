# Contributing to Sonido

Thank you for your interest in **Sonido**.

> [!IMPORTANT]
> **Beta Notice:** Sonido is currently in active **Beta**. Public Pull Requests and Issues are **closed** to the general public until the project exits Beta. Only **Authorized Collaborators** may co-develop during this phase.

---

## Authorized Collaborators (Friends & Trusted Devs)

Development access during Beta (and flexible co-development rights under the [Sonido Source-Available License](LICENSE)) is controlled by **v01dSync**.

- **Repository Invites:** Any GitHub user invited as a collaborator on [`v01dSync/Sonido`](https://github.com/v01dSync/Sonido) is automatically an **Authorized Collaborator** for as long as their collaborator access remains active.
- **Listed Collaborators:** Additional friends/trusted developers authorized by **v01dSync**:
  - `@theogshinigami` *(UI & Feature Auditor)*
  <!-- Add or remove GitHub handles below at any time:
  - `@friend-username`
  -->

> [!NOTE]
> Being an Authorized Collaborator lets you branch, test, and open Pull Requests directly into Sonido. It does **not** grant permission to redistribute standalone binaries, rebrand the app, or publish commercial/public clones.

---

## Opening Pull Requests (Authorized Collaborators & Post-Beta)

When contributing a feature, bug fix, or future Addon integration:

1. **Fork or branch cleanly** from `main` (authorized collaborators should prefer branches or private collaboration forks rather than public mirrors/releases).
2. **Keep changes focused:** One logical feature or fix per Pull Request, matching the existing Rust + Tauri v2 + Svelte 5 architecture.
3. **Run local verification before submitting:**
   ```powershell
   npm run check
   npm run build
   cargo test --offline --manifest-path src-tauri/Cargo.toml
   ```
4. **No incompatible dependencies:** Do not introduce copyleft (`GPL`/`AGPL`) crates or packages that conflict with the [Sonido Source-Available License](LICENSE).
5. **Future Addons / Plugins:** Standalone community addons should target the official Addon API/SDK once published rather than bundling or copying core Sonido code. Feature PRs that add official addon hooks or improvements are welcome once PRs open.

---

## Contributor License Agreement (Inbound = Outbound)

By opening a Pull Request or submitting code/assets to Sonido, you confirm that:

1. Your contribution is your own original work (or you have full rights to submit it).
2. You grant **v01dSync** a perpetual, worldwide, non-exclusive, royalty-free, irrevocable license to use, modify, build, and distribute your contribution inside official **Sonido Desktop** and **Sonido Mobile** releases under the [Sonido Source-Available License](LICENSE) or any future license chosen by **v01dSync**.
