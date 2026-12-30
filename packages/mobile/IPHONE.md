# Ship Floti for iPhone

From a Mac with Apple Silicon to TestFlight. You need Xcode, a paid Apple
Developer membership and an iPhone.

## Once

1. **Install the tools.** Xcode comes from the App Store: open it once and let
   it install the iOS platform. The rest comes with [Homebrew](https://brew.sh):

   ```bash
   brew install node@24 ruby@3.4
   echo 'export PATH="$(brew --prefix node@24)/bin:$(brew --prefix ruby@3.4)/bin:$PATH"' >> ~/.zshrc
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
   ```

   Open a new Terminal window, then:

   ```bash
   corepack enable pnpm
   ```

2. **Get the code.**

   ```bash
   git clone https://github.com/floti-dev/floti.git
   cd floti/packages/mobile
   rustup target add aarch64-apple-ios aarch64-apple-ios-sim
   ```

3. **Find your team's ID.** It is the ten letters and digits under Membership
   details at [developer.apple.com/account](https://developer.apple.com/account).

4. **Make the Xcode project**, with your ID in place of `TEAMID`:

   ```bash
   pnpm ios:release --team TEAMID
   ```

   If a tool is missing it stops and says how to get it. The first time takes a
   while. At the end it says `Ready: Floti 0.1.0, build …, team …` and Xcode
   opens. Your ID is kept in `.apple-team`, which git ignores.

5. **Sign in to Xcode.** In Xcode > Settings > Accounts, add your Apple account.
   Connect the iPhone to the Mac and choose it at the top of the window: Apple
   signs nothing for a team that has no device.

6. **Check the signing.** Click Floti at the top of the left sidebar, then
   Signing & Capabilities. Look at both targets, Floti and FlotiNotifications:
   each shows your team and no red error. Xcode registers the app's IDs and its
   app group with Apple here.

7. **Add the app to App Store Connect.** At
   [appstoreconnect.apple.com](https://appstoreconnect.apple.com): Apps, +, New
   App. Choose iOS and the bundle ID `dev.floti.mobile`. The SKU can be
   `floti`. If the name Floti is taken, use another: the iPhone still shows Floti.

8. **Make a key for notifications.** The relay that sends them needs a key from
   the team that signs the app. [The relay's page](../relay/README.md#apples-key)
   says how to make it and where it goes. The key is a secret: keep it out of
   the repository. Everything but notifications works without it.

## Upload

1. At the top of Xcode's window, choose **Any iOS Device (arm64)**.
2. Choose **Product > Archive**. When it is done, the Organizer window opens
   with the new archive.
3. Click **Distribute App**, choose **App Store Connect**, then **Upload**. A
   warning about missing symbols (dSYM) does not stop the upload.
4. In App Store Connect, open the app's **TestFlight** tab. The build shows as
   Processing, often for some minutes.

## Answer about encryption

When the build is processed, TestFlight shows **Missing Compliance** beside it.
Click **Manage** and answer Apple's questions about encryption.

The answer is yours. What Floti does: it connects over SSH and other encrypted
connections, with standard algorithms, in its own code beside what iOS has.

Apple asks again for each build. Once you know the answer, it can go into
`app.json` as `ITSAppUsesNonExemptEncryption`, under `ios.infoPlist`.

## Add testers

1. In **Users and Access**, invite each tester to your team. They accept by email.
2. In the **TestFlight** tab, click + beside **Internal Testing**, make a group
   and add them and the build.
3. Each tester installs TestFlight from the App Store, opens the invitation and
   installs Floti.

External testers need no place in your team, but Apple reviews the first build,
and its reviewer needs a computer to connect to.

## Try on the iPhone

- Add a computer by scanning its code, and open a session.
- Add a computer over SSH, close Floti and open it again: it still connects.
- Take a picture for a session, and choose one from Photos.
- Hold the microphone in a session and talk: the words come into the message box.
  Lock the iPhone while it listens, and let a call come in: the microphone goes off.
- Turn on notifications and close Floti. One arrives when a session needs you.
- Answer it with Reply. On a permission question, use Allow and Deny.
- Restart the iPhone and leave it locked until a notification arrives. Unlock
  it and open Floti: your computers are still there.

## The next version

1. Quit Xcode, then in `packages/mobile`:

   ```bash
   git pull
   pnpm ios:release
   ```

2. Do **Upload** again. The build number is new each time you run the command,
   and App Store Connect takes each one once: run it again before another upload.

The command makes the Xcode project anew, so changes made to it in Xcode are
lost.
