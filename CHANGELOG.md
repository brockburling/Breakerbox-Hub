Breakerbox Hub changes

1.11.1 (2027-01-01)

- For a Logitech mouse that takes colors without showing them (seen on a G502 HERO): "Color not showing?" on the Mouse page tries five ways to light the mouse, each in a color of its own. The one you see is used from then on.
- Fixed: a device unplugged and plugged back in could stay unlit until Breakerbox was restarted.
- Fixed: "+ Profile" on the Mouse page was squeezed into a tall, narrow button with five profiles.
- The log says what each light zone of a Logitech mouse is set to and what color it shows.

1.11.0 (2027-01-01)

- The Mouse page has a tab for every mouse plugged in, each with its own settings and its own lights.
- Redragon M908 Impact: what each of its buttons does (the twelve at the side too), its five pointer speeds, report rate and profile. They are saved in the mouse itself, for each of its five profiles. Each change is read back, and what was there before is put back if the mouse didn't keep it.
- Redragon M908 Impact: a color now goes to the profile the mouse is on, not always to the first. The mouse's memory is written only when its color or profile changes.

1.10.5 (2027-01-01)

- Logitech mice: Breakerbox asks a mouse one thing at a time, waits longer for an answer among the mouse's own reports, and asks again when an answer is lost. Lights that gave no answer at the start are tried again every few seconds; before, only after plugging the mouse in again.
- The log says what a mouse was asked and what came back when there was no answer, and how the mouse's on-board memory and buttons stand.

1.10.4 (2027-01-01)

- A Logitech mouse running on its own on-board memory takes colors without showing them. The Lighting and Mouse pages now say so, and what to do: turn off "On-board memory" on the Mouse page.
- Fixed: a Logitech device's lights could stop with "NoAnswer", most of all with on-board memory off: answers were lost among the mouse's own reports. Answers no longer get mixed up between the Mouse page and the lights, and Breakerbox asks for the lights again after any trouble.
- Fixed: on a G502 HERO, buttons for DPI, wheel tilt and profiles read "Something else". Breakerbox knows them now, and they work with on-board memory off.
- The profile a mouse is using is always in the list of its profiles.

1.10.3 (2027-01-01)

- New: Windows' own Dynamic Lighting can be turned off (and on again) in Breakerbox, under "Other lighting software" on the Lighting page. Dynamic Lighting can paint over the colors you pick here. "Keep these stopped" keeps it off as well.
- The Mouse page has the mouse's lights, and the Keyboard page those of other makers' keyboards: they follow the Lighting page, and "Custom color" gives one a color of its own. The choice is the same one as on the Lighting page.
- Logitech mice and headsets lit by zone follow moving effects too, not only a steady color.
- Logitech mice and headsets lit by zone: Breakerbox looks every few seconds whether something else has changed the color, and sets the color again if so. The log says when that happens, and what the device says about its lights.

1.10.2 (2027-01-01)

- Fixed: a Logitech mouse plugged in by its cable (the G502 HERO, for one) was offered on the Lighting page and didn't change color. Breakerbox was talking to the stand-in Logitech's service puts up for Windows, not to the mouse. Breakerbox now talks to the mouse itself, and tells the mouse that the PC has its lights. The same goes for other Logitech devices lit this way.
- Breakerbox keeps more sound in hand from half a busy processor on, not only from a nearly full one: sound skipped there too. Until the processor has been calm for two minutes, this adds some hundredths of a second of delay.

1.10.1 (2027-01-01)

- Fixed: with the microphone and channels switched off, the "Add app" list stood still, so apps opened since then were missing from it.

1.10.0 (2027-01-01)

- New: a Startup page. It lists the apps Windows starts when you sign in, with a switch for each, the same as the ones in Task Manager. Turning an app off only stops it from starting by itself.
- Each startup app shows what it costs: how heavy its first minute was (processor time, and how much it read and wrote), and how much of the processor and memory it uses right now and on average. Helpers an app starts are counted with it. Games started from a launcher aren't.
- The startup numbers are measured when Breakerbox starts with Windows, so they appear after the next restart. No other program is opened or touched to measure it.
- Your microphone and your channels have a switch each on the Sound page. Turning one off leaves the other alone. Changing your microphone no longer interrupts what you hear.
- Sound holds up better while the processor is full: Breakerbox keeps more sound in hand as soon as the processor fills up, not only after a skip, and catches up after a hold-up. This adds a few hundredths of a second of delay until the processor has been calmer for a while.
- Breakerbox's window, fans and lights go ahead of ordinary programs, so the window stays usable while a game or a build takes the whole processor.
- Fixed: when your real microphone dropped out for a moment, Breakerbox could take its own microphone and channels out of Windows too. Discord then went to the default microphone, and Breakerbox couldn't be picked again for up to a minute. Breakerbox's devices now stay for as long as they are switched on, your channels keep playing, and the real microphone is tried again within a second.
- Fixed: removing one channel could in some cases unplug all of Breakerbox's sound devices for a moment.
- A microphone that stops sending sound without saying so is noticed and opened again. A sound device Windows has lost is added back.
- The log says when the microphone was muted or switched on or off, and from where: the window, a shortcut, a controller, a profile or undo. Sound skips are written down with how busy the processor was.

1.9.1 (2027-01-01)

- New: the ring of lights on a fifine AM8 Pro microphone, on the Lighting page with everything else. All twelve lights, moving effects too. Only the lights: Breakerbox sends the microphone nothing that could change its mute, volume or sound. The ring gets its own pattern back when Breakerbox closes. Close fifine Genie first. Not tried on a real one by Breakerbox yet.
- The "Add app" list on a sound channel says what to do when an app is missing: open the app first, or type its name.

1.9.0 (2026-12-31)

- Razer Tartarus keys can be changed by hand. The card on the Keyboard page shows every key as it sits on the keypad. Click one and pick what the key presses, with Ctrl, Shift or Alt if you like. Layouts can be added, renamed and deleted, so Razer Synapse is no longer needed to set the keys up (its driver still is).
- Keypad layouts are part of settings backups.
- On a real Tartarus V2, Breakerbox now takes over from Razer Synapse's leftovers and hears the keypad.

1.8.2 (2026-12-31)

- The open window uses far less of the processor on pages where something moves (the Sound page with your microphone on, moving light effects, fans). Those pages were drawn 60 times a second where 30 was meant. Now 30, and 10 while you are working or playing in another window.
- The log says how many times the window was drawn and how long that took.

1.8.1 (2026-12-31)

- Razer Tartarus keys, after a first try on a real keypad: Razer Synapse leaves its own keys in Razer's driver when it is closed, and Breakerbox took that for Synapse still running. Those leftovers are now cleared before Breakerbox takes the keys. A keypad that is busy for a moment is asked again instead of given up on, and a failure that isn't "Synapse is running" turns the switch off instead of trying every two seconds.

1.8.0 (2026-12-31)

- New: a Razer Tartarus V2's keys can be given other jobs, on the Keyboard page. Breakerbox takes the keys through the driver Razer Synapse installed, with Synapse closed, and presses what you chose instead. Layouts can be read in from a profile exported from Razer Synapse 3: keys, keys with Ctrl, Shift or Alt, and the thumb pad. The wheel, macros and HyperShift aren't brought over. Not tried on a real keypad yet: if anything about the driver isn't as expected, Breakerbox hands the keys back and says why.
- The window no longer stalls while Windows is slow to answer about devices and services. On a PC with many devices a single drawing could take up to two seconds, and the window's own thread used more of the processor than the lights did.
- Less work for the part that sends programs to sound channels: Windows' list of sound devices is asked for once a round, and the volume you listen at is read three times a second when the window isn't showing the slider.
- The log says which page was open when drawing the window took too long.

1.7.0 (2026-12-31)

- New: About lists the extra drivers on your PC (PawnIO, usbip-win2, and Razer's own if Razer Synapse put them there), with a button to uninstall each one Breakerbox can remove.
- The sound driver (usbip-win2) is no longer part of Setup's choices. The Sound page offers to install it the first time you want your microphone there, so a PC that never uses Breakerbox's sound never gets the driver.
- Setup leaves each driver's own installer beside Breakerbox, so a driver can be added later without running Setup again. Before one is run, Breakerbox checks that it is still signed by its maker and unchanged.

1.6.4 (2026-12-31)

- The card for other makers' lighting services now says, before you stop Razer's or Logitech's, that stopping one also stops the key bindings and macros set up in that maker's app.
- A Razer keypad's card on Home says "Keypad · Lighting only".
- The log and "Copy PC details" say how much memory and processor time Breakerbox itself has used, and which of its parts did the work, to find what can be made lighter.
- Small wording fixes in the window for lights on your home network.
- Building a release takes far less time (for anyone building Breakerbox themselves).

1.6.3 (2026-12-31)

- Fixed: stopping or starting another maker's lighting service from Home left the card saying "Working…" for good, with its buttons grayed out, until you opened the Lighting page.

1.6.2 (2026-12-31)

- Fixed: the "Battery low" notification could come about once a minute for a Logitech mouse that was nowhere near empty, saying 0 %. Seen with a G502 X on a POWERPLAY mat, which now and then answers 0 % for a moment. A mouse's 0 % is no longer believed, a battery has to read low twice before you are told, and a charger that comes and goes no longer sets the notification off again.

1.6.1 (2026-12-31)

- New: pointer speed, report rate and battery for over 100 Razer mice on the Mouse page, when no Logitech mouse is plugged in. Close Razer Synapse first. Not tried on real ones yet.
- "Screen colors" now reads the screen through the graphics card, which is far less work, and almost none while the picture stands still.
- Philips Hue: bridges are now reached the protected way newer bridges ask for. Still only inside your home network.
- Corsair Commander Core, Core XT and ST: Breakerbox now tells the box what is plugged into each light port, which the lights need to come on.
- The log notes when Windows sees a microphone go muted or unmuted. Breakerbox never mutes a microphone in Windows; this is to help find out why a microphone with a mute button of its own goes quiet.
- "Copy PC details" says whether a Razer Tartarus or Orbweaver keeps what its keys do in itself. Only asked, nothing on the keypad is changed. Windows offers no other way to give only a keypad's keys other jobs without a driver in its core.
- Fixed: a profile set to switch on at a time of day could switch on again after you renamed or removed another profile.
- Fixed: after the output you listen on was lost, Breakerbox kept trying to open it again and again. It now waits until a sound device is plugged in or removed.
- A Razer device left waiting for Razer's app is noticed within 3 seconds.
- Less work for the log while nothing is going on.

1.6.0 (2026-12-31)

- New: sound moves to a second output when the one you listen on is disconnected, and back when it returns. Pick the second output in the list of outputs on the Sound page. It can also take over when a wireless headset Breakerbox knows is switched off.
- New lighting effect "Screen colors": each light takes the color of the part of your main screen it sits in front of. Also as a layer.
- New lighting effect "Key presses": lights come on where you press a key and fade. Lights that aren't on a keyboard flash with each press. Also as a layer. Breakerbox only learns where a key sits, never which key.
- New: a profile can switch on by itself every day at a time you set. Open a profile's Edit window. A time that passed while the PC was off is made up for when Breakerbox starts.
- New: WLED strips, Govee lights and Philips Hue rooms on your home network can follow your colors. Set them up on the Lighting page. Off until you switch it on, and Breakerbox refuses any address outside a home network. Not tried on real lights yet.
- New: fan control for Corsair's Commander Pro, Commander Core, Commander Core XT and Commander ST, when there is no iCUE LINK hub. The Core ones are lit by Breakerbox while it runs their fans, and get their own speeds and lights back when it stops. Not tried on real ones yet: watch your temperatures the first time.
- New: a log. Breakerbox writes down the devices it finds, what goes wrong and what takes too long, in log.txt in its settings folder. "Copy PC details" now includes the latest lines, the PC's graphics card, memory and screens, and other makers' programs that are running. Open the log from the About page. The log stays on your PC.
- Razer devices: a short pause between color messages, since a busy device can drop one. A device left waiting for Razer's app with that app not running is put back in its own mode.
- Home and the Close button now say that key bindings and macros set up in a maker's app only work while that app runs.

1.5.0 (2026-12-30)

- The Lighting page shows your devices in the colors they have right now when there is nothing to light inside the PC, instead of an empty case. Click a device to give that device its own color.
- Home has cards for headsets, controllers and Stream Decks, with their battery where they tell it.
- Every card on Home for a part Breakerbox can change now leads to the right page. Lit devices open on the Lighting page, already picked.
- On the Cooling page, the temperatures share a line with "Fan control" and "Warnings", so the fans start higher up. PCs with fans only on the motherboard no longer see an empty case there.
- Fixed: Home showed the battery of your Logitech mouse on other brands' mice too.
- New: a Windows notification when a mouse, headset or controller runs low on battery, or a part gets hotter than a warning you set, also while the window is closed. Point at the tray icon to see the batteries. Turn notifications off on the About page.
- Lights on Corsair's Lighting Node Pro and Core, Commander Pro, LT100 and Spec Omega case, and on Lian Li's Uni Hub SL V2, AL V2 and SL-Infinity. Lian Li's hubs get one steady color. Not tried on real ones yet.
- Settings and battery for more headsets: SteelSeries Arctis Nova 5, 5X, 3P, 3X, 7P, Nova Pro Wireless and Arctis 7+, Logitech G533 and G535, and HyperX Cloud III S. Battery only: SteelSeries Arctis 9 and GameBuds, and Corsair Void v2, HS80 Max and Virtuoso Max. Not tried on real ones yet.
- If Breakerbox stops because of an error, it starts again by itself in the tray, so fans, lights and sound come back.
- Damaged settings are brought back from the newest backup instead of starting over.
- "Copy PC details" includes the latest problems Breakerbox noted, to help find out what went wrong. Nothing is sent anywhere.

1.4.4 (2026-12-30)

- Fixed: the open window used far more of the processor than it should, most of all behind a game or another app. It now rests there.
- Less work in the background too: one look at the running apps now serves every part of Breakerbox, sound devices rest when nothing plays, and lights left to another app are no longer checked many times a second.
- Fixed: on a PC with only other brands' gear (Razer or Akko, say), Home said no supported devices were plugged in. Home and the setup now show that gear.
- Devices held by Razer Synapse, SteelSeries GG, HyperX NGENUITY or DS4Windows now come with a button to close that app, on Home and on the Lighting page.
- The Lighting page no longer talks about fan colors, the hub or parts your PC doesn't have.
- The setup no longer asks about fans on a PC without fans Breakerbox can control, and it scrolls in a small window.
- The Look page shows opacity, glow, spacing and interface size in percent, and the color picker's plus sits with the other colors.
- Safer settings: they can no longer be lost if the PC loses power while they are being saved.
- Safer uninstalling, and a safer start of Android's USB service: Breakerbox only runs programs from folders other apps can't change.
- Clearer wording in a few places.

1.4.3 (2026-12-30)

- Breakerbox no longer asks every USB device for its name again and again while looking for new gear. Each device is asked once, when it is plugged in. Some devices, such as microphones with their own mute button, may be bothered by constant questions.

1.4.2 (2026-12-30)

- Apps playing sound through a Breakerbox channel are moved to your usual output before Breakerbox closes or updates. Until now their output was simply pulled away, which could crash some apps, such as Jellyfin.

1.4.1 (2026-12-30)

- Fixed: Akko and MonsGeek keyboards showed a rainbow instead of the color you picked.

1.4.0 (2026-12-30)

- Lights on over 200 more devices. None of them has been tried on a real one yet.
  - Keyboards from Logitech (G813, G815, G915 and others lit key by key), ASUS ROG and TUF, Roccat and Turtle Beach Vulcan, Magma and Pyro, Cooler Master, Cherry, HyperX, SteelSeries, and many budget brands with EVision or Sonix boards.
  - Mice from Glorious, Cooler Master, SteelSeries and Razer.
  - Newer Razer keyboards, headsets, speakers and docks, and Razer Blade laptops.
  - Gigabyte motherboards and what is plugged into their light connectors.
- Cherry, Glorious and the older budget keyboards keep their color in their own memory, so they take one steady color and don't follow moving effects.
- Fixed: many Razer mice, keyboards and keypads weren't lit, because Windows keeps that part of the device to itself.
- Over 860 game controllers now show their real name and button names, such as "Left bumper", instead of "Button 5". All their buttons are listed right away.
- Fixed: the About page couldn't scroll, so its last buttons were out of reach on some screens. "Copy PC details" is now at the top.
- Fixed: on motherboards with an ITE fan chip, "Copy PC details" showed a wrong fan percentage while the motherboard was in charge.
- "Copy PC details" now also says which devices aren't lit, and why.

1.3.1 (2026-12-30)

- Lights on Akko and MonsGeek keyboards, and on many other brands built on the same RongYuan boards, such as Epomaker, YUNZII and Attack Shark. They take one color for the whole keyboard, and need to be plugged in with their cable. The keyboard gets its own lighting back when Breakerbox closes. Not tried on a real keyboard yet.
- Cooling: motherboard headers that show no fan speed can now be listed too, with "Show them" under the fans.
- About: "Copy PC details" copies a list of your devices, motherboard and fan readings, to paste where you're asking for help.
- Breakerbox Camera no longer shows the last picture from an earlier app for a moment when a new app opens the camera.

1.3.0 (2026-12-30)

- Motherboard fans: fans plugged into the motherboard now show up on the Cooling page, with the same speeds, curves and presets as every other fan. The motherboard stays in charge of a fan until you pick a preset for the fan, and gets the fan back when Breakerbox closes. This needs PawnIO, the small driver Breakerbox already uses for processor temperature, and covers most boards from the last ten years with a Nuvoton or ITE fan chip.
- If Fan Control, Argus Monitor or SpeedFan is running, Breakerbox leaves the motherboard's fans to that app.
- Memory lights no longer pause while Easy Anti-Cheat, BattlEye or Riot Vanguard is running. FACEIT is the only anti-cheat that still pauses them.
- Breakerbox Camera now works on Windows 10, in 64-bit apps like Discord, OBS and most browsers. While Breakerbox is closed, the camera stays in the list and shows a plain picture with the camera's name.

1.2.4 (2026-12-30)

- Added the Logitech G502 HERO to the Mouse page, with speeds, profiles and button remapping. Many more Logitech gaming mice are now recognized too, by cable or by their wireless receiver.
- Fixed: the Corsair K100 didn't follow the lighting. The same fix covers the K65 RGB Mini, K70 RGB Pro and K70 Pro Mini Wireless.
- Fixed: some Logitech devices were listed as "HID VHF Driver" instead of by name.
- Fixed: the screen on an iCUE LINK cooler was shown as a second pump with no reading, and its lights weren't counted, which could make other lights on the hub flicker. More iCUE LINK fans, coolers and pumps are recognized too, including LX and RX MAX fans and TITAN coolers.
- Smoother breathing and other moving effects on iCUE LINK fans: colors are sent about twice as often, without a hitch each time speeds are read.
- Camera: the preview now fits the window. In a wide window the effects sit beside the picture, so there's no scrolling to reach them.
- While a game's anti-cheat is running, the memory's lights keep the color they already have. The message on Home and Lighting now says so.

1.2.3 (2026-12-29)

- Fans on an iCUE LINK hub: Breakerbox now keeps sending the fans their color, even when the color hasn't changed or the lights are off. This is meant to stop fans from briefly flashing lights of their own.

1.2.2 (2026-12-29)

- Fans on an iCUE LINK hub: fewer messages to the hub, to help with lights that flicker now and then. Colors are no longer sent again every 10 minutes, small speed changes are sent every 5 seconds at most, and speeds are read less often while the window is open. A fan that needs to speed up quickly still does so right away.

1.2.1 (2026-12-29)

- Fixed: undo and redo closed the fan curve you had open. It now stays open and shows the curve you went back to.
- A profile now remembers the changes you make while you're using that profile.
- Right-click a profile to rename or remove the profile.
- Clearer wording in many places.
- Fixed: undoing one thing could drop changes you hadn't saved yet on another page, like new mouse buttons.

1.2.0 (2026-12-29)

- Undo. Every change shows a small note in the corner with an Undo button. Up to three show at once, and each fades after a few seconds. You can turn the notes off on the About page.
- Recent changes, on the About page: the last 50 changes, each with Undo, or Redo if you undid it. The list is still there after a restart.
- Ctrl+Z undoes the last change and Ctrl+Y brings it back.
- Profiles: save how things are set under a name and switch back with one click. Each profile can cover sound, lights, cooling, mouse, camera, controller buttons and Breakerbox's own look. Switch from the button at the top, the tray icon, a shortcut, or a controller or Stream Deck button.
- Switching profiles never adds or removes channels, soundboard sounds, mixes or fan presets, and it can be undone like any other change.
- A few changes can't be undone, like making a new profile in the mouse's memory or stopping another app's lighting service.

1.1.1 (2026-12-28)

- Fans on an iCUE LINK hub: speeds and colors are now sent when they change, not every second. Repeating them all the time may be what made fan lights flicker. A fan that is plugged back in gets both right away.

1.1.0 (2026-12-27)

- "Check for updates" on the About page opens the download page in your browser, next to the version you have. Breakerbox itself still never goes online.
- Fans on an iCUE LINK hub: the connection for colors is now opened once and kept open. It used to be reopened every second, which may have let a fan flash its own colors.
- Fixed: LED strips could flash when their controller (LS100) stopped answering. Breakerbox keeps sending the color instead of starting over every second, and the Lighting page says what to do.

1.0.0 (2026-12-27)

The first full release. It is in daily use on one PC. The README lists the hardware support nobody has tried on the real thing yet.

- Back up your settings on the About page. "Back up now" makes a backup, and Breakerbox makes one by itself daily, weekly or monthly (weekly unless you change it), but only when something changed. The last 10 automatic ones are kept.
- Restoring a backup restarts Breakerbox with those settings. Your current settings are backed up first, so you can go back again. A damaged backup changes nothing.
- Backups are in a "backups" folder beside Breakerbox's settings. Soundboard sounds and pictures you picked aren't copied, only which ones they are.
- Clearer wording in the EQ: it no longer talks about your voice on a channel.
- New pictures and videos of the app.
- The README says what has been tried on real hardware and what hasn't.
- Setup now includes usbip-win2, the free driver that the microphone and sound channels need. It is offered like PawnIO, and you can leave it out. It isn't offered if you already have it.
- Intel processor temperature. It uses PawnIO, which Setup offers. Not tried on a real Intel PC yet.
- AMD processor temperature works with PawnIO too, so AMD's Ryzen Master Monitoring SDK is no longer needed. It is still used if you have it.
- Background blur and a picture behind you now work on any PC, including ones with AMD or Intel graphics. An RTX card with NVIDIA's video effects still does it on the graphics card.
- Fixed: Breakerbox and Setup wouldn't open on a PC that had never had Microsoft's Visual C++ files installed, or on Windows 10.
- Fixed: memory use crept up by about 200 MB a day while your microphone and channels were on.
- Fixed: installing again after an uninstall could be refused because of files Breakerbox had left in its own folder.
- Fixed: all sound could skip for a moment the first time you played a soundboard sound. Its file is now read in the background.
- Fixed: all sound could skip every few seconds while your chosen microphone, or an output one of your mixes plays on, was unplugged.
- Fixed: every light on the fan hub could go dark for half a second when the hub turned down a single message. It is now asked again first.
- If your lights ever flicker, lights-log.txt in Breakerbox's settings folder says what happened and when. It stays on your PC.
- Safer: Breakerbox runs with administrator rights, so it now only loads plugins from Windows' own plugin folder (Common Files\VST3) and NVIDIA's effects from Program Files.
- Safer: Setup and Uninstall only load Windows' own libraries from Windows' own folder, and Setup no longer runs the PawnIO installer from the temporary folder.
- Phone cameras: an address outside your own network is refused even if it was put in the settings file by something else.
- Uninstall now says that removing your settings removes your backups too.
- Sound files that claim an impossible speed are refused instead of filling up memory.
- The camera part no longer holds on to a little memory each time an app opens Breakerbox Camera.

0.69.0 (2026-12-27)

- A livelier look. Tiles and buttons have a hint of light on them, pages settle in as you switch, and a soft light behind the page follows the tab you open.
- On the picture of your case, every light glows in its own color.
- Sliders have a round knob and fill up as you move them. Sound levels get brighter toward the end.
- Temperature and fan speed lines are shaded, with a glowing dot at the latest reading.
- Clearer wording on every page: shorter, without jargon, and always saying what "it" is.
- Click a fan's name on its tile to rename it. The separate name box is gone.
- The keyboard picture fills the page, and the settings on the Mouse page line up.
- In Light mode, numbers and highlighted words are easier to read, and slider tracks show inside boxes.
- Fixed: the headset equalizer's sliders were unevenly spaced.

0.68.0 (2026-12-27)

- Sound holds up better while the processor is full. Breakerbox keeps a little sound in reserve, and now keeps more of it (up to about 80 ms) when a hold-up is heard, then goes back to the usual delay once things are calm. It also asks Windows for the first turn among sound programs, and checks for new sound several times more often.
- With "Keep it out of screen shares" on, the output has room for a tenth of a second of sound instead of three hundredths, for the same reason.
- Every open app on a channel shows under it, whether or not it is making sound.
- "Add app" sits next to the list of apps, so it is always in view.
- Fixed: some games never showed as playing. Windows gives no sound level for them, so Breakerbox goes by the channel's own.

0.67.0 (2026-12-27)

- Use an iPhone or Android phone as a camera. "Add a phone" on the Camera page connects to DroidCam (iPhone and Android) or IP Webcam (Android), over Wi-Fi by the address the app shows, or over USB. Background blur, looks, mirroring and Breakerbox Camera all work with it.
- Cameras without settings of their own, like the webcams some phone apps add to Windows, are listed too. They used to be left out.
- With more than one camera, pick which one from a list at the top of the Camera page. Breakerbox Camera uses the one you picked, also after a restart.
- A phone is only connected to when you add it or use its picture, and only on your own network.
- Fixed: with every tab showing in a narrow window, Look and About overlapped Camera and Sound.
- DroidCam and IP Webcam were both tried on a real phone. An iPhone wasn't yet. The free DroidCam puts its own watermark on HD video; IP Webcam's live picture has none.

0.66.0 (2026-12-27)

- Controller tab, shown only while a controller, Stream Deck or MIDI device is connected. Each button can press a key or click, control media, change or mute a sound channel, mute your microphone, play a soundboard clip, switch lights or scenes, or open an app.
- Works with Xbox controllers, PS4 and PS5 controllers (DualSense Edge too), and any other game controller Windows lists. That includes the Xbox Adaptive Controller and the PlayStation Access controller. Games still get every button as usual.
- PS4 and PS5 controllers show their battery, and their light bar follows your lighting.
- Stream Decks: words and a color on each key, brightness, and dials. A key turns red while what it mutes is muted. Breakerbox leaves it alone while Elgato's Stream Deck app is running.
- MIDI: press a key or move a knob to add it. A knob can follow a channel's volume or the brightness of your lights.
- A controller you haven't given anything to do is only listened to while its page is open.
- "Raw mic" and "Raw camera" are now called "Unfiltered mic" and "Unfiltered camera".
- None of the controllers has been tried for real yet. They were built from public documentation and tested against simulated devices.

0.65.0 (2026-12-27)

- Headset tab, shown while a supported headset is connected: hearing yourself, battery, turning off by itself, and the equalizer inside it. For 13 families of headsets from SteelSeries, Logitech, Corsair and HyperX.
- Lights on over 200 more devices from SteelSeries, HyperX, Roccat, ASUS, Corsair and Redragon, on top of the Razer and Dynamic Lighting ones. That includes ASUS motherboards with Aura over USB, and Corsair keyboards, mice and mats from before and after the K70 RGB PRO.
- AMD graphics cards: temperature, fan speed and fan curves. The card follows the curve by itself, always goes to full speed when it is too hot, and gets its own curve back when Breakerbox closes.
- NZXT Kraken coolers, Smart Devices and RGB & Fan Controllers: pump and fan speeds, coolant temperature and lights. Used when the PC has no Corsair hub. A Kraken always goes to full when its liquid reaches 50 °C, whatever the curve says.
- The Mouse and Keyboard tabs are always there. Any mouse gets Windows' own pointer settings, and any keyboard can have its keys swapped. The Camera tab is hidden when there is no camera.
- "Close" works for NZXT CAM too.
- Fixed: the memory used by background blur (about 400 MB) stayed in use after the camera stopped if your sound channels were on. It is given back within a few seconds now.
- None of the new hardware has been tried for real yet. It was built from public documentation and tested against simulated devices.

0.64.0 (2026-12-27)

- Lights on other makers' keyboards, mice, mats and headsets. They follow your lighting effects by themselves, across their own lights, and each can have a custom color or its own layer.
- Works with anything that follows Windows' standard for lit devices (Dynamic Lighting), 132 Razer devices, keyboards that use VIA, and more Logitech gear plugged in by cable. All of it was built from public documentation and tested against simulated devices, not real ones yet.
- Gear shows up on Home and Lighting only while it is connected.
- Colors are never stored in the gear. VIA and Dynamic Lighting devices get their own look back when Breakerbox closes.
- Breakerbox leaves a device alone while its maker's app, OpenRGB or SignalRGB is running.
- Cooling, Lighting, Mouse and Keyboard tabs are hidden when your PC has nothing for them.

0.63.1 (2026-12-27)

- The motherboard follows your lighting effects like everything else in the case. Its "Control with Breakerbox" switch is gone. Pick it to give it a custom color, or use it in a layer.
- The three dots are gone everywhere. Right-click a scene, effect, layer, channel, sound, fan preset, category or mouse profile for the same menu.
- Removed the firmware check. It could only send you to the maker's own app, so it wasn't much help. Breakerbox now never goes online.

0.63.0 (2026-12-27)

- Make your own lighting effects. "Make an effect" on the Lighting page lets you place up to 8 colors on a bar, choose how they move (across, down, outward, around each fan, scattered), and what the brightness does (fade, heartbeat, trail, twinkle). The case shows it as you make it.
- Effects can react to sound, GPU or CPU heat, or the coolant. The color can change, the brightness can rise, or lights can fill up like a meter. For sound, Breakerbox reads only the volume level. Nothing is recorded.
- Six ready ones to start from: Comet, Aurora, Lava, Starlight, Sound meter and GPU heat.
- Your effects sit beside the built-in ones and can be edited, copied or deleted. They work as layers too.
- Lights with a custom color keep it while one of your effects runs.
- The picture of the case shows colors moving around each fan, not one color per fan.
- Layers that move up and down now do so across the whole case, not only on the keyboard.

0.62.1 (2026-12-27)

- "Keep out of screen shares" is on your voice chat's channel now, instead of under all of them. It stops people watching your stream from hearing themselves, and says so. If you had it on, it moves over by itself.
- With it on, Breakerbox tells you if apps with no channel would be silent.

0.62.0 (2026-12-27)

- Channels show the apps you can hear right now, each with its own icon, name, volume and small moving bars. Click one for its volume or to take it off.
- "3 apps" at the right of a channel opens the whole list: every app on it, with its icon, its volume while it has one, and a cross to take it off. "Add app" is there too.
- An app playing into a channel you never put it on (through "Everything else", or its own sound settings) shows as well, with "Always play here".
- Apps go by readable names: "Escape From Tarkov", "Riot Client Services", "Microsoft Edge".
- Taking an app off a channel can be undone for eight seconds.
- How loud new games start is yours to set for each game channel, from 5 to 100 %, in its "..." menu. It was always 50 %.
- Icons are read once from each app's file, as Explorer does, and kept with your settings. No app or game is opened for it.

0.61.0 (2026-12-27)

- Sound: the microphone and the channels are on one page again. Your microphone and its effects are on the left, the channels with the mixes under them on the right. In a narrow window they stack.
- A game you add to a game channel is turned down to 50 % the first time it plays there, unless it is quieter already. After that its volume is yours to change. The channel's "..." menu turns this off.
- Every thin outline is drawn the same on all sides and round its corners, at any interface size. Before, at sizes other than 100 %, sides came out brighter or dimmer than each other and corners broke into dots.
- Effects and channels have the same plain outline. The blue edge on effects that were on is gone, since their switches already say it.
- Closing the window no longer hands memory back to Windows while your microphone or channels are on, which could break up the sound for a moment.
- The tabs along the top no longer run into each other in a narrow window.

0.60.2 (2026-12-26)

- Fixed: sound playing through a channel could crackle while the processor was full. The parts that carry channels' sound now ask Windows to run on time, as your microphone's already did.
- The sound no longer waits for the window or for lists of programs, which could be held up on a busy PC.
- What you listen to keeps about a hundredth of a second in hand, and is kept in step with your output, so a short delay isn't heard and long sessions don't skip.
- Windows is asked not to slow Breakerbox down while its window is shut or behind others.
- If what you hear still skips, the Channels card says how many times.

0.60.1 (2026-12-26)

- Uninstalling now undoes what Breakerbox set up in Windows: Breakerbox Camera's registration, the "Raw mic" and "Raw camera" names if a crash left them, key remaps made on the Keyboard page, and start-up tasks from older versions. Another program's remaps, or another copy's camera, are left alone. Key remaps made before this version are only taken away once you have pressed Apply again.

0.60.0 (2026-12-26)

- Your microphone in Breakerbox is Windows' default microphone while it is on, for calls and for everything else, and stays that way if something changes it. Before, Breakerbox put the plain microphone back as the default each time its own devices came up. "Make it the default in Windows" on the Microphone tab turns this off.
- The microphone behind it is called "Raw mic" in other apps while Breakerbox's is on, so it isn't picked by mistake. The camera behind Breakerbox Camera is called "Raw camera" the same way ("Rename the camera behind it" on the Camera page turns that off). Both get their own names back when Breakerbox closes; after a crash, the next time it starts.
- If an app is using the raw microphone anyway, the Microphone tab says which one and what to pick instead, and Home's microphone pill shows it. The Camera page does the same for the raw camera.
- "Windows' own microphone" keeps meaning the real one you had as the default, now that Windows' default is Breakerbox's.

0.59.3 (2026-12-26)

- Fixed: with On-board memory off, the mouse's buttons, its picture and its stored speeds vanished from the Mouse page after Breakerbox was restarted or lost touch with the mouse for a moment, and the remaps stopped. A new mapping couldn't be saved then either. The mouse won't say which profile it is on in that state, so Breakerbox now puts it on its memory for the moment it needs to read or save.
- While the buttons are still being read, the page says so.

0.59.2 (2026-12-26)

- The picture of the mouse lights each button as you press it with On-board memory on as well, while the Mouse page is open.
- Fixed: if the mouse's stored buttons couldn't be read the first time, Breakerbox never asked again and couldn't take the buttons over.

0.59.1 (2026-12-26)

- When Windows shuts down, restarts or signs you out, Breakerbox now closes properly first: the mouse goes back to its own memory, and the sound devices, lights and fans are handed back. Windows used to cut it off where it stood.
- The firmware check shows the version your Corsair LINK hub and Logitech mat really run. The two are asked for it, which changes nothing on them, and not while iCUE or G HUB has them.

0.59.0 (2026-12-26)

- Mouse: with On-board memory off, Breakerbox does the buttons' jobs itself, live, using the mapping on the Mouse page. When Breakerbox closes, the mouse goes back to its own memory; when it starts again, it takes the buttons over again. A button left on what it does anyway (left click, say) stays the mouse's own click.
- The picture of the mouse lights each button as you press it while Breakerbox is doing them.
- The profiles and stored speeds stay on the page with On-board memory off, since the buttons use them. The note over the buttons is gone.
- A mouse that can't hand its buttons to the PC says so and stays on its own memory.

0.58.1 (2026-12-26)

- Fixed: if Windows failed to list a channel for a moment, every program on it was taken off and put back two seconds later, which cut its sound out twice. Programs now stay where they are until the channel is back.

0.58.0 (2026-12-26)

- Home has "Check for firmware updates" above the devices. Pressed, it puts a line under each device: its firmware version where the device gives one, "up to date" or an "Update available" pip where its maker publishes the newest version, and otherwise a link to the maker's page. A click on the line opens that page, and pointing at it says how that maker's firmware is installed.
- What the check does, and all it does: it reads each device's version from Windows' own records (no device is opened), and for a device whose maker publishes its newest version on a public support page it reads that one page with Windows' own curl. Nothing about you, this PC or its devices is sent. It only goes online when you press the button, and Breakerbox never installs firmware. Today the only maker page it can read a version from is Elgato's for the Facecam; Corsair, Logitech and the Wave:3 get a link.
- Mouse: with On-board memory off, the note over the buttons says what is happening ("On-board memory is off, so the mouse is using its plain buttons. Switch it on to use these.") in place of a line that read backwards.
- Eye contact is off the camera's list of things to build.

0.57.14 (2026-12-26)

- On a PC where Breakerbox has kept nothing yet, it lights everything it can from the first start: the graphics card, the memory, the light strips, the keyboard and the mouse mat, like the motherboard. Anything another maker's service is holding is taken as soon as that service is stopped. Each can still be handed back to its own lighting on the Lighting page. A PC that already has its choices kept is left as it is.
- The walk-through's words say so.

0.57.13 (2026-12-26)

- A new icon and logo: a white B on electric blue with a lightning bolt cut through it, its upright a fader with a yellow cap. It is the icon of the program, of Setup and of the uninstaller, so it shows in the taskbar, the tray, Task Manager, the Start menu, Windows' list of installed apps, and on the About page and Setup's window.
- The motherboard's lights are lit by Breakerbox from the start and follow the color for everything, like the rest of the case. Its tick box under "Everything" is gone: click the motherboard in the picture of the case to give it a color of its own or hand it back to its own lighting. It also follows a change of color or brightness without the Lighting page being open.
- Breakerbox Hub's two tasks in Windows' Task Scheduler are in a folder of their own, "Breakerbox Hub" ("Start" and "Start in tray"), where they used to sit loose in the list as "Breakerbox" and a string of letters. Tasks made under the old names are moved over the first time this version starts.

0.57.12 (2026-12-26)

- A fan Breakerbox sees for the first time starts on the Balanced preset, in place of a steady 40 %. The pump keeps its steady speed. Fans it has already seen are left exactly as they are, and a fan you set to "Steady speed" yourself stays there.

0.57.11 (2026-12-26)

- Mouse: the picture of the mouse with a line from each button to its setting shows in an ordinary-sized window now (it used to need a very wide one, so most windows only got the plain list). A click on a button in the picture, on its line, or on its name opens its list. The button, its line and its setting light up together, and stay lit while the list is open. To make room, the buttons go under the settings until the window is about 1450 wide, then beside them.
- Cooling: a preset is open in the editor the first time you come to the page (Balanced, where there is one), so there is a curve to look at straight away.
- Presets and scenes have three dots that open the same menu as a right-click.
- Home: a tile says nothing under its lines while its device is simply working. "Ready", "Controlled" and "Lighting controlled" are gone; "Coming", "Untested", "held by" and the like still show.
- Cooling's "Fan control · On" pill has the same green dot as Home's.

0.57.10 (2026-12-26)

- Tick boxes are proper boxes now: a small square that fills and draws its tick when on. They used to be a dark dot that looked like something else.
- Every box you type in has a thin edge and some room inside, so it reads as a place to type before you click it, and its hint ("Name") is in the quieter color, not mistaken for something already typed.
- The line under the chosen tab slides along to the next tab.
- Home: each pill at the top has a dot (green and softly breathing while on, hollow while off), and the light behind a device's drawing swells under the pointer. The pill says "Fan control", the same name the Cooling page uses; Lighting's note does too.
- The walk-through shows a drawing of each thing it found in place of a plain list, each step fades in, and each step's main button is filled.
- Fixed: cards on Sound, Mouse, Camera and Keyboard stopped a little short of the window's right edge, and the graphics card's fans were narrower than the picture of the case above them. They fill their room now.
- Fixed: Lighting's side panel ran off the right edge of the window. Its three layer buttons wrap now.
- Lighting: Colors and Arrange are at the left, like the Sound page's tabs. The square for any other color is the same size as the others and marked with a plus.
- Sound: a channel's name sits against its picture (it was pushed toward the middle). The Soundboard has one way to add a sound, the empty pad, in place of two.
- The mouse's On-board memory tick is the same box as the rest.

0.57.9 (2026-12-26)

- Fixed: the dot going round each fan's ring jumped whenever the fan's speed changed. It now carries on from where it was.
- The graphics card's fans sit under the picture of the case, in the room that was empty there, where they used to hang below everything.

0.57.8 (2026-12-26)

- Your voice's effects are edited right on the Effects card: Customize, the dots (or a right-click) to move, copy or remove one, Add effect, the Voice cleanup slider and the sound check are all there, and the separate effects window is gone. Each effect sits on a block that lights under the pointer and is edged while it is at work.
- The microphone, the output you listen on and its Windows volume are at the top right of every Sound tab. They left the microphone card and the Channels card, and the sound check's own "Plays on" is gone.
- Stream mix moved in with the mixes: "+ Stream mix" adds it, and its name there removes it.
- A program you put on a channel stays on it in Windows' own sound settings when Breakerbox stops, so Windows remembers it. Windows plays it on your usual output while Breakerbox's devices are away.
- Fixed: a program on a channel could keep playing somewhere else, because Windows keeps a second choice of output for voice chat and Breakerbox only set the first. Both are set now.
- A program taken off every channel is cleared in Windows too, even if Windows remembered the channel from an earlier run.

0.57.7 (2026-12-26)

- Mouse: the Buttons card sits beside the settings in an ordinary-sized window (it used to need a very wide one), so nothing is below the fold.
- Look: three cards across (Colors, Shape and size, and a Sample that shows your changes as you make them, with Saved looks under it) in place of one long strip.
- Soundboard: bigger pads that share the card's whole width, an empty "+ Add a sound" pad after the last one, and a picture in its heading.
- Home: while other makers' lighting software is shown open, its tile sits beside the sensors, so your devices start higher up.

0.57.6 (2026-12-26)

- Windows' own effects (Voice Clarity, under "Audio enhancements") are switched off on your microphone, your channels and Stream mix each time they come up, so only Breakerbox's effects change the sound.
- The Microphone tab has an Effects card of its own beside your microphone: every effect in order with its own switch and what it is for, and Edit effects.
- "Where each one goes" is now "Mixes", and its columns widen to fill the card.
- Lighting's brightness has a sliding switch in place of its On and Off pair, and a mouse profile's dots sit against it without a box of their own.

0.57.5 (2026-12-26)

- Undo for mouse profiles: after renaming or removing one, an Undo button shows for eight seconds. Putting a removed profile back only switches its place on again in the mouse's list; its buttons and speeds were never erased.

0.57.4 (2026-12-26)

- Fixed: a name you gave your microphone before switching it on wasn't used until the next change. Your microphone and your channels now take their names in Windows a few seconds after they come up.

0.57.3 (2026-12-26)

- Sliding switches in place of the Off and On pairs: your microphone, fan control, Breakerbox Camera, a camera's preview, start with Windows, and the Look page's size setting.
- The walk-through's fans step and microphone step each have a picture.
- The Sound page's two cards have a small picture in front of their headings: a microphone, and a speaker.
- Mouse profiles and soundboard categories each have three dots beside them that open Rename and Remove with an ordinary click.

0.57.2 (2026-12-26)

- The old fixed "Second mix" is gone from inside the program too (it had already left the window): mixes of your own do its job.

0.57.1 (2026-12-26)

- Your microphone can have a name of your own in Windows, as a channel has: "Name in Windows" on its card. It is "Mic out" until you change it, and programs that already picked it keep it.
- Lighting: a removed layer shows "Undo" for eight seconds.
- The walk-through has Back on every step after the first.
- Lighting: the case picture shows the chosen effect moving (breathing, color cycle, waves), as the lights themselves do.
- A soundboard tile has three dots in its corner that open its settings with an ordinary click; a right-click still does too.
- The Keyboard and Mouse pages show a picture of the device when there is none to set up yet.

0.57.0 (2026-12-26)

- A first-run walk-through: what Breakerbox found, then one question a step (other makers' apps in the way, fans and pump, microphone and channels, start with Windows). Nothing changes until you say so, every step can be skipped, and steps that don't apply aren't shown. It shows once; "Run setup again" on the About page brings it back.
- Home says what is on at a glance (fans, microphone and channels, start with Windows); each takes you to its page.
- Sound: removing a channel, a sound, a mix or a category shows "Undo" for eight seconds.
- A soundboard tile fills along its bottom edge as its sound plays.
- Your microphone's card draws the way your voice goes (microphone, effects, other apps), with dots moving along it while sound flows.
- Cooling: on the case picture a dot goes round each fan's ring, faster the faster the fan turns.

0.56.0 (2026-12-26)

- VB-CABLE is gone from Breakerbox: your microphone and the channels are Breakerbox's own sound devices, with one switch for both. "Mic out" is now "Your microphone" and "Virtual audio outputs" is "Channels". In Windows the microphone is still "Mic out (Breakerbox)", so nothing that picked it has to pick again.
- The Sound page has three tabs: Microphone (your microphone and its effects), Channels (the channels, and beside them where each one goes: the mixer without its repeated "You hear" column) and Soundboard.

0.55.1 (2026-12-26)

- The Sound page's Devices tab is gone: your main volume is the Volume slider under Listen on, and the rest is Windows' own.
- Cooling: the "Right now" list is gone, since every tile already shows its speed.
- Lighting: the side panel is wider, so nothing in it is cut off at the window's usual size.
- The README is rewritten to say what Breakerbox does today, with a shorter list of what hasn't been tried.
- A tidy-up of the wording. The Mouse page loses three lines of explanation (what On-board memory means is shown when the pointer rests on it); the Virtual audio outputs card says what channels are in one line and no longer repeats which microphone to pick; the notes under it, under Stream mix and on the About page are shorter.

0.55.0 (2026-12-26)

- The release is one file: Breakerbox Hub Setup. Breakerbox Camera's library is inside the program now and put in place when the camera is switched on, so an installed Breakerbox has its camera (Setup never carried the library before). The loose program file and the VB-CABLE folder are no longer made.
- Uninstalling takes Breakerbox Camera's library away with the rest.

0.54.13 (2026-12-26)

- The Mouse and Camera pages have their devices by the time you open them: they are looked for as the window opens, not when the page is first shown. The camera's picture, and its light, still start only when you open the Camera page.
- The Sound page opens at once. Only its Devices tab waits for the list of the PC's sound devices, which is now looked for as the window opens, and the list from the last time is shown until the new one is in.

0.54.12 (2026-12-26)

- The "+ Program" list keeps its full height wherever it opens (it came out a sliver near the bottom of the window), and lists the programs you have open, the ones with a window, in place of every background program. Typing in the search box still searches everything running.

0.54.11 (2026-12-26)

- "+ Program" stays open while you type, and lists every open program: the ones playing sound first, then everything else, with a search box to narrow it. The same for every other menu with a name box or a slider in it (categories, a sound's settings, mouse profiles, EQ presets, a mix's menu, a program's volume): they no longer close at the first click inside.
- A game with a channel of its own is sent there within half a second of starting, and isn't moved again if Windows already has it there. Moving a program's sound makes it drop out for a moment, which is what happened as a League game came in.

0.54.10 (2026-12-26)

- Every volume slider follows the mouse wheel while the pointer is over it: your voice, the channels, the mixer, the main Volume, each program's volume, the Devices tab and a sound's level on the soundboard. The page behind stays still meanwhile.

0.54.9 (2026-12-26)

- Quitting or updating Breakerbox while a game plays into a channel no longer leaves the game on a dead sound device (League froze that way). On the way out, Breakerbox gives every program back its usual output, waits a moment, then takes its own devices away, and only then ends.

0.54.8 (2026-12-25)

- With "Keep it out of screen shares" on, sound is as loud as your output is set in Windows again. Held that way, Windows no longer turned the output down itself, so everything came out at full; Breakerbox now applies that volume, and follows the volume keys.
- A Volume slider under Listen on: your main volume, with the sound going there moving behind the handle. It is Windows' own volume for that output.
- Each program on a channel shows its own volume, and clicking it opens a slider for it: the same volume Windows' Volume mixer shows. "Take off this channel" is in the same menu.

0.54.7 (2026-12-25)

- Mouse profiles: "+ Profile" makes one in the mouse (a copy of the one in use, under your name, and the mouse switches to it); right-click a profile to rename or remove it. The mouse holds five.
- Only the profiles the mouse itself lists as in use are shown. Before, every stored place that held something was listed.

0.54.6 (2026-12-25)

- The soundboard plays MP3, OGG and FLAC files as well as WAV.
- A sound's tile can carry a picture of your own (PNG or JPEG): right-click the tile, "Picture…".
- The Devices tab shows a live level bar on every device, playing and recording.
- Right-click to rename or remove: a lighting layer (also move it up or down), a sound channel's name, and your own EQ presets ("Rename or remove" in the presets list). A channel's name lights up under the pointer.

0.54.5 (2026-12-25)

- A sound's Trim menu draws the sound out: drag on the picture to set where it starts and ends. The numbers under it still work.

0.54.4 (2026-12-25)

- Each channel on the Virtual audio outputs card has its own volume slider and Mute, with its level moving behind the handle. It is the same volume as the mixer's "You hear".

0.54.3 (2026-12-25)

- Soundboard shortcuts: right-click a sound, "Set a shortcut", and press the keys (Ctrl or Alt with a letter or number, or an F key). They play the sound from any program while Mic out is on. Keys another program already has are refused, and the tile says so.
- The old fixed "Second mix" is gone from the window. If it was on, it comes back as a mix of your own with the same channels.

0.54.2 (2026-12-25)

- Channels are laid out as blocks with room between them: name, a longer level bar and Effects on one line, and under it the channel's programs as chips. Click a chip to take that program off; "+ Program" adds one.
- The Mic out and Virtual audio outputs cards fill the width of the window, and the Soundboard has the whole width for its tiles.

0.54.1 (2026-12-25)

- "Keep it out of screen shares" under Listen on: Breakerbox holds what you listen on for itself, so a share of your whole screen doesn't hear what Breakerbox plays there. Off unless switched on. Not yet proven with a real share.

0.54.0 (2026-12-25)

- The soundboard is tiles: click one to play it. Right-click a tile for its name, level, what a second press does, trim, category, color, picture and Remove.
- Soundboard categories you make and name ("+ Category"), shown across the top with All; right-click one to rename or remove it. A sound added while a category is showing goes into it.
- The Soundboard tab says when Mic out is off and the sounds can't play.

0.53.14 (2026-12-25)

- The noise gate opens ahead of a word ("Opens ahead", 10 ms unless changed, up to 30), so a word's first sound isn't clipped. Gates already set up get it too.

0.53.13 (2026-12-25)

- Mic out's sound is run on time while a game has the processor busy: its threads are marked for Windows as carrying live sound, which they weren't.
- The Mic out card counts each time its sound broke up, and says so when it has.

0.53.12 (2026-12-25)

- A game its anti-cheat guards (League of Legends) is now listed under a channel's Programs like any other program. Breakerbox reads programs' names from Windows' own list and no longer opens a program to ask.
- Programs has "Add a program by name": type part of a name to pick from what is running, or add a name as typed for a program that isn't running yet.
- Programs sent to "Game" or "Music" reach them again: Windows had numbered those two devices ("2- Game"), and the sending looked for the plain name.
- The About page says why Breakerbox asks for administrator permission, and whether it has it.

0.53.11 (2026-12-25)

- Channels go by their own names in Windows: "Game" and "Discord" where Windows called each one "Speakers". A new channel takes its name the next time Mic out starts.
- "Listen on" has a level bar showing sound going to what you listen on.
- A channel Windows had numbered ("2- Game") is known as Breakerbox's own again, so it no longer shows among the outputs to listen on.

0.53.10 (2026-12-25)

- Each channel under Virtual audio outputs has a live level bar beside its name, like the microphone's.

0.53.9 (2026-12-25)

- VB-CABLE is no longer mentioned on a PC that doesn't have it.
- Mic out's On button no longer greys out and asks for VB-CABLE when Breakerbox's own sound devices can be used. Switching Mic out on now switches Virtual audio outputs on with it when there is no cable.

0.53.8 (2026-12-25)

- Soundboard: "Trim" on each sound sets where it starts and ends and how long it fades in and out. A dot on the button marks a sound that has been trimmed or faded; "Play it whole" undoes it.

0.53.7 (2026-12-25)

- The motherboard is on Home with the other things inside the case, and in the case picture on the Lighting page: its outline shows its lights' color, and clicking it opens its switch and color like the graphics card's and the memory's.
- Temperatures are read every second (it was every two) and their numbers glide from one reading to the next, where they used to sit and then jump.

0.53.6 (2026-12-25)

- Soundboard: each sound has a way of playing. Stop (press again to stop it early), Restart (press again to start it over), Overlap (each press plays over the last, as before) and Loop (repeats until pressed again).

0.53.5 (2026-12-25)

- A plugin's settings travel with Copy, Paste and Import from: the same plugin already in the list you paste into takes the copied settings, and otherwise a new one is added set the same.
- With Breakerbox's own sound devices available, Mic out says to switch Virtual audio outputs on, where it used to ask only for VB-CABLE.

0.53.4 (2026-12-25)

- Effects can go from one channel to another. In any effects list: "Copy" in an effect's "..." menu copies that one as it is set, "Copy all" copies the whole list, "Paste" puts them into the list you are in, and "Import from" brings in another channel's (or your voice's) effects in one step. An effect of a kind already there takes the copied settings; others are added.

0.53.3 (2026-12-25)

- Mixer: each crossing of a row and a mix sits on a tile of its own. It is lit where the row is in the mix, bare where it isn't, and red where it is muted, so the grid can be read at a glance.

0.53.2 (2026-12-25)

- A microphone that drops out and comes back: Breakerbox goes back to your chosen microphone by itself within a few seconds of it returning (before, it stayed on whichever microphone had stood in). Your effects, voice cleanup included, stay exactly as set throughout, and the Microphone tab says while a stand-in is in use.

0.53.1 (2026-12-25)

- The Sound page has tabs of its own: Microphone (Mic out, your voice, its effects, and the channels), Mixer, Soundboard and Devices (the PC's own sound devices). Each has the page to itself instead of everything sharing one long page.
- The Mixer has room now: its columns are full width until there are too many to fit, and only then narrow.

0.53.0 (2026-12-25)

- Mixes of your own (step 5 of 6): the Mixer on the Sound page has "Add mix". Each mix is a column: tick your voice and any channel into it and set how loud each is there. Click a mix's name to rename it, choose the outputs it plays on, set its level or remove it. Up to four.

0.52.8 (2026-12-25)

- Groundwork for mixes of your own (step 3 of 6): a mix plays on the outputs ticked for it. An output that goes away is looked for again every few seconds. Nothing on the Sound page has changed yet.

0.52.7 (2026-12-25)

- Groundwork for mixes of your own (step 2 of 6): the sound of each mix is now added up as it flows, from the channels in it at their levels there. It plays nowhere yet and nothing on the Sound page has changed.

0.52.6 (2026-12-25)

- Groundwork for mixes of your own on the Sound page (step 1 of 6): how a mix, its outputs and each channel's place in it are kept in the settings. Nothing on the Sound page has changed yet.

0.52.5 (2026-12-25)

- Presets on the Cooling page light up under the pointer, and a right-click on one offers Rename and Remove. Renaming is done in place: Enter keeps the name, Escape drops it.
- Lighting layers: "Find free profiles" opens Corsair's page of free iCUE profiles in your browser, for bringing in with "Import iCUE profile".

0.52.4 (2026-12-25)

- "Close" buttons are on every page where another maker's app can have a device: Cooling, Lighting, Keyboard and Sound now, as well as Home, Mouse and Camera.
- ADATA's and Dell's lighting programs are among those "Other lighting software" can stop.
- With Mic out off and its page not showing, the sound part sleeps until it is asked something, where it looked four times a second before.

0.52.3 (2026-12-25)

- Stopping a maker's lighting service from "Other lighting software" also closes that maker's app if it is running (ASUS, MSI, Gigabyte, ASRock, Razer, SteelSeries, Cooler Master, NZXT, Lian Li, Thermaltake), so it can't start the service again.
- Less work in the background: the motherboard's lights and loaded plugins no longer wake Breakerbox many times a second when nothing is happening. They sleep until a color changes or a plugin's screen is open.

0.52.2 (2026-12-25)

- Motherboard lights follow a color change at once (it took a couple of seconds).

0.52.1 (2026-12-25)

- Motherboard lights: red and green were the wrong way round (cyan came out purple). Fixed.

0.52.0 (2026-12-25)

- The motherboard's own lights: on a PC with an ASRock board lit over USB, the Lighting page has a "Motherboard" switch. Switched on, the board takes your color and brightness (or a color of its own), goes dark with Lights Off, and gets back what it showed before when switched off. It shows one steady color for now: moving effects and layers don't reach it yet.

0.51.9 (2026-12-25)

- Groundwork for the motherboard's own lights (ASRock boards lit over USB): Breakerbox can ask the board which places it has for lights and how each is set. Nothing in the app uses it yet.

0.51.8 (2026-12-25)

- Memory: after the camera's picture or its background effect is switched off, Breakerbox hands the memory it no longer uses back to Windows. Before, about 400 MB stayed in use until Breakerbox was restarted.
- "Close iCUE" also stops ASUS's LightingService, which iCUE uses for the graphics card's lights and leaves running.

0.51.7 (2026-12-25)

- "Close" buttons: where another maker's app has a device (on Home, and on the Mouse and Camera pages), a button closes that app and stops the services it leaves running. It works for iCUE, G HUB, Wave Link, Camera Hub, OpenRGB and SignalRGB, and never touches an anti-cheat program.
- OpenRGB and SignalRGB now only pause the lights. The Mouse page's buttons and speeds are no longer paused by them.
- The words say "is running", not "is open": a program can be running in the background with no window.
- Camera: the picture no longer stays frozen after a file box was open over Breakerbox.

0.51.6 (2026-12-25)

- Lighting has On and Off, beside Brightness: Off makes every light Breakerbox has go dark and keeps your colors and effects for when it comes back on.
- Breakerbox lets go of the lights while OpenRGB or SignalRGB is running, so two programs don't send colors to the same lights and make them flicker.
- The memory's lights now run while Riot Vanguard is running. Other anti-cheat programs still pause them.
- Mouse: clicking a button on the drawing opens that button's list (it opened and shut at once before).
- Sound: when two effects that are on do the same job (the built-in EQ and TDR Nova, say), the chain says so.
- Camera: the picture background says how to choose a picture, and has "Choose another…".

0.51.5 (2026-12-24)

- A lighting layer can cover just one ring of the fans: "Fans' first ring" or "Fans' other ring", offered while the second ring color is on. So each ring can have an effect of its own.

0.51.4 (2026-12-24)

- Camera: each setting that has been changed gets its own "Reset", which puts just that one back to the camera's default.

0.51.3 (2026-12-24)

- A wave or rainbow layer can travel up and down the keyboard instead of across ("Up and down"). Lights with no place up and down change together.
- An imported iCUE wave that ran up and down comes over that way.

0.51.2 (2026-12-24)

- A wave layer has a "wave length": how much of the way across its colors take up. Under 100 %, the wave is a band that travels, and the rest shows the layer under it.

0.51.1 (2026-12-24)

- Lighting layers reach single keys. A layer can cover the keys picked on the Keyboard page, and a layer on the whole keyboard now runs across it key by key, so a wave travels over the keys instead of the keyboard changing color all at once.
- An imported iCUE profile's layers come over on the keys they were on in iCUE. A layer that was on a hub's lights covers everything on the hub; one on the mouse mat covers the mat; one on lights Breakerbox doesn't have is left out.
- A layer can cover "Everything on the hub" with one tick.
- The Keyboard page's picture shows what the layers put on each key, moving as they move.

0.51.0 (2026-12-24)

- VST3 plugins can be used as effects. In a microphone's or a channel's effects, "Add effect" has "Plugins on this PC", listing the VST3 plugins installed in Common Files\VST3. A plugin sits in the chain like any other effect: a switch, move up and down, remove.
- "Open" beside a plugin opens the plugin's own screen in a window. What is set there is heard at once and is remembered for the next start.
- A plugin that delays the sound says by how much, and one that can't be loaded says why.

0.50.5 (2026-12-24)

- Groundwork for VST3 effects: a plugin's settings can be read, kept and given back, so they survive a restart. Nothing in the app uses it yet.

0.50.4 (2026-12-24)

- Groundwork for VST3 effects: a plugin's controls can be listed by name, and moving one changes the sound. Nothing in the app uses it yet.

0.50.3 (2026-12-24)

- Groundwork for VST3 effects: a plugin's own screen can be opened in a window of Breakerbox's, and the knobs turned on it are heard. Nothing in the app uses it yet.

0.50.2 (2026-12-24)

- Groundwork for VST3 effects: Breakerbox can load a VST3 plugin's file and run sound through it. Nothing in the app uses it yet.

0.50.1 (2026-12-24)

- Lighting: the case picture shows your layers moving, so you see a stack before looking at the lights themselves.

0.50.0 (2026-12-24)

- Lighting in layers. Under Everything, Layers stacks effects of your own: each layer has its effect (Steady, Gradient, Wave, Color shift, Rainbow, Breathing, Rain), up to six colors that can each be made see-through, how long a turn takes, how bright, which way it travels, and the things it covers. The top layer shows over the ones under it. With no layers, lighting works as before.
- Lighting: "Import iCUE profile" brings over the lighting layers of a profile saved from iCUE, with their effects, colors and pace.

0.49.2 (2026-12-24)

- Cooling: full control of the graphics card's fans. The tile shows each fan's own speed with its line over time, and has "Steady speed": a slider from the least the card allows by hand up to 100 %, and a Full button. Presets work as before.
- Cooling: when the card is hotter than 85 °C its fans are held at full speed. Before, they were handed back to the card.

0.49.1 (2026-12-24)

- Sound: the compressor and the noise gate can set themselves. "Set it for my voice" listens to you talk for five seconds and sets the compressor; "Set it for my room" listens to three seconds of quiet and sets the gate just above the room's noise. Everything can still be changed by hand afterwards.

0.49.0 (2026-12-24)

- Cooling: the graphics card's own fans. A "Graphics card fans" tile shows how fast they turn and lets you give them one of your presets, which they then follow by the card's own temperature. Left on "The card decides", nothing changes. Under the lowest speed the card allows by hand (30 % on this card) and above 85 °C the card decides for itself, and the fans are handed back to it when Breakerbox Hub closes.

0.48.0 (2026-12-24)

- Cooling: the temperature warnings are a pill beside Fan control that says what is watched ("Warnings · GPU 90 °C, CPU 90 °C"). Click it for the list. It opens by itself while anything is over its warning.
- Cooling: "From iCUE" is now Import. It lists your iCUE curves, and can bring every curve over from a Fan Control settings file you choose.
- Mouse: in a wide window the Buttons card sits to the right of the settings and takes the rest of the width; in a narrower one it goes back underneath.
- Camera: a picture behind you. Background has Off, Blur and Picture; Picture takes a .png file and puts it in place of the room. Needs NVIDIA's video effects, like the blur.

0.47.3 (2026-12-24)

- Cooling: while the Cooling page is open, fan and pump speeds are read from the hub five times a second and shown as read. Only a read: how the fans are driven is unchanged, and it stops a second after you leave the page.
- Cooling: "From iCUE" in Presets lists the fan curves you made in iCUE and makes a preset of the one you click. iCUE's file is only read.
- Sound: a second mix. "Second mix" adds one more microphone for a recording program, with its own choice of channels and levels in the mixer. It always carries your voice and the soundboard.
- Lighting: a second color for the fans' other ring, with a slider for how many lights are in the first ring.

0.47.2 (2026-12-24)

- Lighting: three more effects for everything at once. Wave sends a bright band of your color across the case; Pulse beats twice and rests, like a heartbeat; Watercolor drifts soft, pale colors across the case.

0.47.1 (2026-12-24)

- Sound: the de-esser's and the EQ's graphs show your voice live behind them, as soft bars from low to high, so you can see where to put a point.
- Camera: the Auto tick beside Exposure says what unticking it does: holds the shutter speed and lets you set it by hand.

0.47.0 (2026-12-24)

- Mouse: the profiles stored in the mouse are listed by name, and another one can be switched to. Its buttons and speeds then show. Switching writes nothing to the mouse.

0.46.10 (2026-12-24)

- Sound: each channel has a small picture beside its name (a game pad, a note, a speech bubble, a globe, a play mark, or a plain dot). A new channel gets one from its name; change it under "...".
- Camera: Hide settings puts the camera's settings away while the window is wide, so the picture has all of it.

0.46.9 (2026-12-24)

- Cooling: the fans' speed lines can show the last 1, 5 or 15 minutes, chosen under "Right now".
- Mouse: clicking a button on the drawing of the mouse opens that button's list.
- Camera: Grid puts framing lines in thirds over the preview. Only you see them.
- Sound: the sound check says where it plays and lets you choose, the same choice as "Listen on".

0.46.8 (2026-12-24)

- Cooling: each fan's tile shows where its speed has been over the last minute, as a line with its lowest and highest.
- Cooling: the temperature warnings sit in a small tile under "Right now" instead of across the whole page, each warning on two short lines.
- Cooling: a speed moves to each new reading in five steps over the second, instead of sitting still and then jumping. The hub is still asked once a second; the steps between are worked out.
- Camera: Take a picture saves what the preview shows to Pictures\Breakerbox Hub as "Picture 0001.png" and so on, and Open pictures folder shows that folder.

0.46.7 (2026-12-24)

- Cooling: each fan and pump speed is shown as its average over the last half second.
- Mouse: the five pointer speeds stored in the mouse can be changed and saved to it, with the one it starts at and the one used while DPI shift is held. A place can be left Off.
- Every page: a tile's edge lights softly while the pointer is over it.

0.46.6 (2026-12-23)

- Cooling: the case picture is bigger, and each fan's speed is written on the fan's own hub, where it can't run into the next fan or the light strips.
- Cooling: clicking a fan in the picture marks its tile and scrolls to it; clicking a tile marks the fan in the picture.
- Cooling: speeds and temperatures move steadily toward each new reading instead of gliding, stopping and gliding again.

0.46.5 (2026-12-23)

- Anti-cheat is called by its name. A card that said "held by vgtray" now says "paused for Riot Vanguard", and Home and Lighting say why: the memory's lights are paused while anti-cheat runs. There is no Stop for anti-cheat, on purpose.
- Home: the services that can hold your devices (iCUE's, ASUS's and the rest) are listed with Stop and Start, the same list as on Lighting, and shrink to the same pill once all are stopped. An open app that has its devices (iCUE, G HUB, Wave Link, Camera Hub) is named, with what to quit.

0.46.4 (2026-12-23)

- Sound: EQ presets of your own. In an EQ's settings, type a name and press Save preset; it joins the Presets list for your voice and every channel, and can be replaced or removed there.
- Cooling: the temperatures along the top and each fan's percent glide to a new reading.

0.46.3 (2026-12-23)

- Home: the temperature tiles sit level with each other. Each one after the first sat a little lower than the one before.

0.46.2 (2026-12-23)

- Home: the device pictures have more to them. Each has a shadow under it and a sheen along its top; the keyboard has a space bar, the microphone a grille, the camera a glass lens, the mouse both side buttons, and fans have seven blades.
- Cooling: fan and pump speeds and the coolant temperature glide to a new reading instead of jumping, and a fan's tile lifts while the pointer is over it.

0.46.1 (2026-12-23)

- Home: the temperature tiles sit on the same columns as the device cards under them.
- Cooling: "Right now" lists every fan and the pump by name with its speed, then the coolant, with the numbers lined up. Before, it showed only the average, the fastest fan and the pump.
- Cooling: the case picture and "Right now" sit down the left, with the fans' tiles beside them instead of under them.
- Lighting: "Other lighting software" shrinks to a pill once every service is stopped. Click it to open the list again.

0.46.0 (2026-12-23)

- Sound: a mixer. Your voice and every channel down the side; You hear, Mic out and Stream mix across the top. Each crossing has its own level, with a tick for whether the sound goes there at all, and each mix shows its level at the bottom. The channel list under it keeps the programs, effects, names and colors.

0.45.0 (2026-12-23)

- Mouse: a picture of the mouse with every button on a line out to its setting. Point at a setting and its button lights up. Pointer speed is a slider.
- Home: the sensors run across the top, each with its line beside the number, and the number glides to a new reading. Device cards have a soft light behind the picture, say what the device is doing right now (fan speeds, the mouse's battery, Mic out), and seem to lift under the pointer.
- Cooling: a picture of the case with each fan's speed where the fan sits, and the numbers that matter beside it.
- Sound: your voice on the left, the channels on the right, with the PC's own devices under them.

0.44.2 (2026-12-23)

- A page fades in softly when you pick its tab.

0.44.1 (2026-12-23)

- A channel can be louder or quieter for other people and for your stream than it is for you: "In Mic out" and "In stream" under "..." on its row.

0.44.0 (2026-12-23)

- "Everything else": choose a channel for every program you haven't given a channel of its own, and one slider sets how loud all of them are (what Wave Link's System channel does). Windows' own sounds stay on your usual output.

0.43.3 (2026-12-23)

- EQ presets: Flat, Warm, Clear, Radio and Less boom, under Presets in the EQ's settings. Pick one and adjust from there.
- Channels have a color: a dot beside the name, chosen from six under "...".

0.43.2 (2026-12-23)

- One switch for all of your voice's effects, beside the Effects button on the Sound tab.

0.43.1 (2026-12-23)

- Channels: "..." on a channel renames it (it keeps its level, programs and effects) or removes it.
- The Stream mix shows its level beside its tick box.
- Channels and Mic out stay smooth over long sessions: tiny corrections you can't hear take the place of an occasional skip.

0.43.0 (2026-12-23)

- Effects on channels: every channel has an Effects button with the same chain as the microphone's (EQ, compressor, noise gate, limiter, voice cleanup and the rest), so a game can be tamed or a voice chat cleaned up before you, Mic out and the Stream mix hear it.

0.42.0 (2026-12-23)

- Stream mix: tick it under Virtual audio outputs and OBS (or any recording program) gets a second microphone, "Stream mix (Breakerbox Hub)", carrying your voice with its effects, the soundboard, and every channel ticked "To stream". Leave your voice chat's channel unticked and a stream has your game and music without it.

0.41.0 (2026-12-23)

- Channels take programs: under Programs on a channel, tick any program that is playing sound and it plays into that channel from then on, whenever it runs. Untick it to give it back to your usual output. A program plays into one channel at most.

0.40.1 (2026-12-23)

- Virtual audio outputs: "Listen on" chooses which of your real outputs you hear the channels on.

0.40.0 (2026-12-23)

- Virtual audio outputs, on the Sound tab: sound devices made by Breakerbox Hub itself, with no VB-CABLE. Switch them on and Mic out shows up in Discord, OBS and games as "Mic out (Breakerbox)". They need usbip-win2, a free, open driver you install yourself; Breakerbox Hub never installs a driver.
- Channels: add one for your game, your voice chat, your music (Game, Discord, Game chat and Music with one click, or any name). Each shows up in Windows as a speaker, "Speakers (Game)", for programs to play into. Every channel has a volume slider with its live level inside it, Mute, and Remove.
- "To mic" on a channel lets other people hear it too, through Mic out.
- You hear every channel on your usual output. When Windows switches your usual output or microphone to a newly added device, Breakerbox Hub puts it back at once.

0.39.0 (2026-12-23)

- The microphone has a panel of its own: on the Sound tab, press Effects. It shows the microphone, how loud it is before and after the effects, and the effects your voice goes through, in order, each with a switch.
- Effects to choose from, all built in: Voice cleanup, Low cut, Noise gate, De-esser, EQ, Compressor and Limiter. Add effect puts another in the chain; the "..." beside each moves it up or down or removes it. The low cut, noise gate and compressor you had set are carried over.
- Voice cleanup: an AI model that keeps your voice and takes the room away (fans, keys, traffic), from Weak to Strong. It runs on this PC with a free, open model (DeepFilterNet 3); nothing is sent anywhere. Your voice goes out about 0.04 s later while it is on.
- Customize opens an effect's own settings. The EQ and the de-esser have points to drag on a graph; the noise gate shows your voice against its threshold and says Open or Closed, and its threshold now reaches loud rooms.
- Sound check: record a few words, then play them back on repeat through your effects and change them while you listen. Only you hear it.
- A change to an effect is heard while you make it, not when you let go.
- Cooling: once Breakerbox Hub runs your fans, the "Control fans and pump" card shrinks to a small "Fan control" pill. Click it for the switch; Minimize shrinks it again. It scrolls with the page now.

0.38.5 (2026-12-23)

- Nothing you can see yet. The Sound tab's trial with several devices of Breakerbox Hub's own at once: "Mic out", "Game" and "Music" together, each with its own sound. When Windows switches your usual output or microphone to a newly added one, it is put back within a few hundredths of a second.

0.38.4 (2026-12-23)

- Nothing you can see yet. The Sound tab's trial, the other way round: a speaker of Breakerbox Hub's own that programs can play into, which Windows lists as "Speakers (Game)". What a program plays reaches Breakerbox Hub in about 9 ms on this PC, against 80 to 91 ms through VB-CABLE.

0.38.3 (2026-12-23)

- Nothing you can see yet. A trial for the Sound tab: Breakerbox Hub can make a microphone of its own that Windows lists as "Mic out (Breakerbox)", with no VB-CABLE, through the open usbip-win2 driver. On this PC its delay measured 31 to 41 ms, against 80 to 91 ms through VB-CABLE.

0.38.2 (2026-12-23)

- The microphone's volume slider on the Sound tab shows how loud your voice is right now, moving inside the slider.

0.38.1 (2026-12-23)

- Home: a device's card lights up softly under the pointer, and clicking it opens that device's page.
- The Facecam and the Wave:3 are marked Ready on Home.
- The Mouse tab uses the window's width: settings on the left, buttons on the right.

0.38.0 (2026-12-23)

- Effects on your voice, built into Mic out: Low cut (rumble and desk thumps out), Noise gate (quiet between words) and Compressor (a fuller, more even voice), each with its own strength. Switch on "Hear yourself" to try them.
- Soundboard sounds join after the effects, so they aren't changed by them.

0.37.1 (2026-12-23)

- The Sound tab uses the window's width: Mic out on the left, the PC's sound devices on the right.
- VB-CABLE's own package comes along with Breakerbox Hub, untouched. Where VB-CABLE isn't installed, the Sound tab opens its folder so you can run its setup yourself. VB-CABLE is donationware by VB-Audio (vb-cable.com).

0.37.0 (2026-12-23)

- Mic out, on the Sound tab. Breakerbox Hub takes your real microphone, sets how loud it is, and offers the result to other programs as a microphone: in Discord, OBS and games, pick "CABLE Output". It needs VB-CABLE, a free virtual sound cable (vb-cable.com).
- Choose the microphone, set its loudness (up to 200 %), mute it, and hear yourself to check how you sound. Bars show how loud the microphone and the outgoing sound are.
- Soundboard: add WAV files and play them. Other people hear them through Mic out and you hear them on what you listen on. Each sound has its own loudness.

0.36.0 (2026-12-23)

- Mouse buttons. The Mouse tab lists every button with what it does, read from the mouse. Choose a new job for a button (a click, a mouse function, a key from A to Z, a number, F1 to F24, or a media key) and press "Save to the mouse".
- Button jobs are kept in the mouse's own memory, so they work on any PC with nothing running. The mouse's stored profile is read back after saving, and put back as it was if the mouse didn't keep the change.

0.35.0 (2026-12-23)

- Mouse tab: an "On-board memory" switch. On, the mouse uses the buttons and settings stored in it. Off, it ignores them and runs on its plain buttons.

0.34.1 (2026-12-23)

- The list of what a key can act as is in a sensible order: A to Z, the numbers, F1 to F24, then the other keys, with the media keys last.
- F13 to F24 can be chosen as what a key acts as.

0.34.0 (2026-12-23)

- Key remapping on the Keyboard tab. Pick one key and choose what it acts as: another key, or nothing. Remapped keys are marked with a dot and listed under the picture.
- Remaps are kept in Windows' own key table, so they work with Breakerbox Hub closed and look like ordinary keys to games. They apply to every keyboard and take effect after you sign out or restart. Windows asks for permission when you press Apply.
- The keyboard picture now shows with the lights switched off too.
- The build no longer shows a harmless warning about Breakerbox Camera's library.

0.33.1 (2026-12-23)

- Keyboard tab: drag a box over the keys to pick several at once (hold Ctrl or Shift to add to what is picked).
- Every key in the picture now has its label, including Previous and the three small buttons at the top left.
- The keyboard follows the color on the Lighting page unless "Custom color" is ticked. The Keyboard tab no longer gives it a color of its own without saying so.

0.33.0 (2026-12-23)

- New Keyboard tab. It shows a picture of the K70 RGB PRO: click keys to pick them and give them a color of their own, or set the whole keyboard's color. The media keys, the three small buttons, the logo and the space bar are included.
- Keys with their own color follow the brightness and effect set on the Lighting page.

0.32.3 (2026-12-23)

- The window no longer waits on its once-a-second check of fans, temperatures and devices before drawing: that check now runs in the background. The wait could make the camera preview skip pictures.
- When the preview misses pictures, the line under it also says how long the window's slowest draw took.

0.32.2 (2026-12-23)

- Under the camera preview, a line now says how many pictures a second are being drawn and whether any were missed.

0.32.1 (2026-12-23)

- Smoother camera picture. The preview now shows each picture as it arrives instead of checking on its own clock, which showed some twice and skipped others.
- Breakerbox Camera hands other programs each picture exactly once, in step with the real camera.

0.32.0 (2026-12-23)

- Camera settings are remembered. What you set on the Camera tab is kept and given back to the camera whenever Breakerbox Hub starts, the camera is plugged in again, or Camera Hub has been open.
- With exposure on Auto, Brightness is now called "Lighter or darker" and shows how far from the camera's own judgment the picture is (+0.0 is none). "Reset to defaults" puts it at +0.0 instead of the camera's dark starting value.
- Fixed the picture not coming back after another program (such as Camera Hub) had the camera: the camera is opened again and asked again.

0.31.1 (2026-12-23)

- Fixed the camera picture looking dark, harsh and blocky in 0.31.0: its colors were being read the wrong way (darks crushed, lights blown), and the preview was read at a small size and stretched.
- The preview is now read at full size and shrunk with care, and Breakerbox Camera hands its picture on in the color range other apps expect.
- Lighting: the checkbox now reads "Keep these services stopped".

0.31.0 (2026-12-23)

- Breakerbox Camera now shows your camera's picture, with blur, mirror, flip and the look, to whatever app picks it. Breakerbox Hub reads the camera only while an app is using Breakerbox Camera or the Camera page is open, also with the window closed to the tray.
- Size and smoothness: 720p or 1080p, at 30 or 60 fps, chosen under the preview. The preview follows the fps. After changing either, pick Breakerbox Camera again in the other app.
- The preview and Breakerbox Camera share one reading of the camera, so both can run at once.
- Mirror, flip and blur cost little (the graphics card does the blur's color work). A color look still costs a lot of processor at 1080p and 60 fps.

0.30.0 (2026-12-23)

- Breakerbox Camera, first part: a camera of Breakerbox Hub's own that other apps can pick. Switch it on under the preview. The first time, Windows asks for permission once, to be told where the camera's file is.
- For now it shows its name, not the picture: sending it the picture with your effects comes next.
- It is there while Breakerbox Hub runs (also with the window closed) and gone when Breakerbox Hub quits.

0.29.0 (2026-12-23)

- Background blur in the camera preview, with a strength. It uses NVIDIA's video effects, which this PC already has (an RTX card and NVIDIA's own files, as Camera Hub and NVIDIA Broadcast install them). Breakerbox Hub ships none of NVIDIA's files, and only offers the blur where they are found.

0.28.1 (2026-12-23)

- iCUE's services are listed on Lighting with the other makers', with the same Stop and Start.
- "Keep stopped ones stopped when Breakerbox Hub starts" now covers only the services you stopped here, iCUE's included. The Cooling page has the same checkbox for iCUE's service.
- The camera preview turns on by itself when you open the Camera page. Switch it off and it stays off until you switch it on again.

0.28.0 (2026-12-23)

- Camera: the preview now sits to the right of the settings and fills the rest of the window.
- Camera effects, under the preview: Mirror, Flip, and color looks (Warm, Cool, Vivid, Faded, Black and white, or your own .cube file) with a strength. For now they show in the preview only: other apps still get the plain picture.
- Lighting: other makers' lighting services found on this PC (ASUS's LightingService, and MSI's, Gigabyte's, ASRock's, Razer's and others where installed) are listed with Stop and Start, and can be stopped each time Breakerbox Hub starts.
- A PC without a device or a maker's software no longer sees its parts: the keyboard, mouse mat and light strips show only when plugged in, and the wording no longer assumes Corsair or Logitech.
- The keyboard and mouse mat are listed as working on Home.

0.27.0 (2026-12-22)

- Camera preview: a Preview switch on the Camera page shows the camera's picture above its settings, so you can see what a slider does.
- It is off until you switch it on, and stops when you leave the page or close the window. The camera's light is on while it shows.
- Other apps may not be able to use the camera while the preview is on.

0.26.1 (2026-12-22)

- The Mouse tab no longer blinks away. A wireless mouse drops an answer now and then; one or two missed answers are ridden out.
- A mouse that really has gone to sleep stays on the page, marked Asleep, and what you choose is set when it wakes.

0.26.0 (2026-12-22)

- A Mouse tab: the mouse's name and battery, its pointer speed (DPI) and its report rate, both changeable.
- What you choose is kept by Breakerbox Hub and set again each time the mouse wakes or is switched on, with the window open or closed. The mouse's own memory isn't changed.
- A speed picked with the mouse's own button stands until the mouse next sleeps.
- The mouse is left alone while G HUB is running.

0.25.0 (2026-12-22)

- Temperature warnings, on the Cooling page. Add one for anything Breakerbox Hub reads (CPU, GPU, coolant), each with its own limit.
- Each warning can send the fans to full while it is over. The pump keeps its own setting.
- While something is over its limit, a line across the top of every page says so, and so does the tray icon when you point at it.
- A warning clears once the reading is 3 degrees back under its limit, so it doesn't flicker.
- With a warning set, temperatures are read every couple of seconds even while the window is closed.

0.24.0 (2026-12-22)

- The rest of the rename: the program file is Breakerbox Hub.exe, Setup is "Breakerbox Hub Setup", and it installs into a "Breakerbox Hub" folder with a "Breakerbox Hub" shortcut and line in Windows' list of installed apps.
- Installing over an older "Breakerbox" replaces it: its program file, shortcut, and line in the list go, your settings and your choice to start with Windows stay. One installed in a different folder is removed once the new one is in.
- The development build's file is Breakerbox-Hub.exe (a build tool limit: no space allowed there). Task Manager shows it as Breakerbox Hub.

0.23.0 (2026-12-22)

- The program is now called Breakerbox Hub: in its window, the tray, Task Manager, and Windows' start-up list.
- Settings move by themselves from the old "Breakerbox" folder to "Breakerbox Hub" the first time this version starts. Nothing is lost.
- Still under the old name until the next version: the program file (Breakerbox.exe), Setup and the uninstaller, the install folder, and the shortcuts.

0.22.2 (2026-12-22)

- During Spin up the other fans are now asked for 0 % instead of 20 %. The hub may still keep them turning slowly. The pump is left as it is.
- Spin up ends at once if the processor or graphics card reaches 80 °C, and the fans go back to their presets. Hot coolant still sends everything to full speed, as always.

0.22.1 (2026-12-22)

- Spin up now lasts up to 45 seconds instead of 12. The fan is asked for full speed at once, but the hub brings it up gradually, so 12 seconds ended before the change was plain to see. Stop ends it sooner.

0.22.0 (2026-12-22)

- Effects (breathing, color cycle, rainbow wave) now reach the graphics card and memory too.
- Flash lights now darkens everything else Breakerbox controls, the graphics card and memory included, so only the one fan is lit.
- The Cooling page has the same two ways to tell fans apart as the Lighting page: Flash lights and Spin up. Spin up is there for fans, where you can watch the speed change.
- Light strips: both of the controller's sockets are driven now, and it is told on every update that Breakerbox has the lights. The first version lit nothing on a real LS100.

0.21.0 (2026-12-22)

- Custom color for the graphics card, memory, light strips, keyboard, and mouse mat: once "Control with Breakerbox" (or the device's switch) is on, tick Custom color and pick one. Without it, the device takes the color set for everything.

0.20.0 (2026-12-22)

- A Sound page: everything that plays and everything that records, each with its level and a Mute switch, and "Default" on the ones Windows uses. The microphone's level here is its gain.
- Wave Link's own channels are listed apart, under "From Wave Link". Elgato's devices are left alone while Wave Link is running.
- This is Windows' own level for each device. Breakerbox's own mixer, channels, and effects are not here yet.

0.19.0 (2026-12-22)

- The Camera page adds three of the Facecam's settings that Windows doesn't offer by itself: Metering (center, or the whole picture), Anti-flicker (off, 50 Hz, 60 Hz), and Noise reduction.
- Still to come for the camera: shutter speed set by hand, saving into the camera, and the effects.

0.18.0 (2026-12-22)

- A Camera page: the Facecam's own zoom, exposure, brightness, white balance, contrast, saturation, and sharpness, with Auto for exposure and white balance and a Reset to defaults button. They are set on the camera itself, so every program sees the same picture. Any other camera with settings of its own shows up the same way.
- The camera is only opened while the page is showing and its picture is never started, so its light stays off. The page pauses while Camera Hub is running.
- Not here yet: shutter speed, metering, noise reduction, anti-flicker, saving into the camera, and the effects (mirror, blur, looks).

0.17.0 (2026-12-22)

- Lighting scenes: on the Lighting page, with nothing picked, type a name and choose Save scene to keep the lights as they are now (color, brightness, effect, custom colors, and which devices are switched on). Click a scene to go back to it; right-click one to delete it. Up to 12.

0.16.1 (2026-12-22)

- Home shows "Lighting controlled" on the light strips, keyboard, and mouse mat while Breakerbox has their lights.

0.16.0 (2026-12-22)

- Mouse mat lighting for the POWERPLAY: a Mouse mat switch under "On the desk" on the Lighting page. Turned on, the mat's logo takes the color and brightness set for everything (a steady color, whatever the effect). The mat has no way to be told to go back to its own lighting, so it keeps the last color until it is unplugged; nothing is saved to it.
- Colors for the light strips, keyboard, and mat are now sent in the background, so a moving effect on the strips or keyboard doesn't slow down the fans' effects.

0.15.0 (2026-12-22)

- Fan curves can be steps: tick Steps under a curve and each point's speed holds until the next point, so a fan changes speed only at the temperatures chosen.
- Copy and Paste for curves, to carry one to another preset or to another thing the same preset goes by. A pasted curve is fitted to the new temperature range.

0.14.0 (2026-12-22)

- The light strips and the keyboard follow the effect too: Breathing, Color cycle, and Rainbow wave, at the chosen speed. Each changes color as a whole for now; a wave running along the strips or across the keys comes later. The graphics card and memory stay on the steady color.
- Fixed: lights that Breakerbox controls outside the hub were only looked after while the window was open. With the window closed to the tray, the light strips would have gone back to their own effect after a few seconds. They are now kept up in the background.

0.13.0 (2026-12-22)

- Keyboard lighting for the K70 PRO: on the Lighting page, with nothing picked, there is a Keyboard switch under "On the desk". Turned on, the whole keyboard takes the color and brightness set for everything. Nothing is saved to the keyboard: turned off, or with Breakerbox closed, it shows its own lighting again.
- One color for the whole keyboard for now; colors per key come with the Keyboard page.

0.12.0 (2026-12-22)

- Light strips on the LS100 controller: on the Lighting page they are the bar under the case. Click it and turn on "Control with Breakerbox" and they take the color and brightness set for everything. Turned off, or with Breakerbox closed, they go back to their own effect.
- The strips stay on the steady color for now, like the graphics card and memory.

0.11.0 (2026-12-22)

- Lighting effects for the fans and the pump: Steady, Breathing, Color cycle, and Rainbow wave, with a speed from 1 to 5. Rainbow wave runs across the case by where each fan sits in the Lighting page's picture, so arranging the fans changes how it flows.
- Effects need Cooling to be on, since that is when Breakerbox controls the hub. The graphics card and memory stay on the steady color for now.

0.10.0 (2026-12-22)

- Cooling presets have a Response section: ignore changes under a chosen size, so a fan doesn't keep adjusting; a limit on how fast it speeds up and slows down, in percent per second; and, for a preset that goes by more than one thing, whether the highest, lowest, or average speed is used.
- The safety rules still come last: hot coolant sends everything to full speed at once, whatever limit is set.
- Shorter, plainer wording across the Cooling page.

0.9.0 (2026-12-22)

- Lighting: memory. Corsair VENGEANCE RGB DDR5 sticks are drawn beside the processor in the case. Click them and switch on "Control with Breakerbox" to light them in the page's color and brightness. Off until you switch it on.
- This needs PawnIO (Breakerbox Setup can install it). Breakerbox opens it only for the moment a color is sent, and leaves it alone while iCUE or an anti-cheat program (Vanguard, Easy Anti-Cheat, BattlEye, FACEIT) is running.
- Nothing is saved on the sticks: they go back to their own effect at the next power on.
- Home lists the memory with how many sticks have lighting.

0.8.0 (2026-12-22)

- Setup can install PawnIO, the small signed driver memory lighting needs. It is a "Memory lighting" choice in Setup, on by default, shown only when the PC doesn't have PawnIO yet. PawnIO's own installer runs unchanged, and its license is put beside Breakerbox.
- FACEIT's anti-cheat won't start while PawnIO is installed; Setup says so next to the choice.
- Removing Breakerbox leaves PawnIO in place, since other programs may use it. It has its own entry in Windows' list of installed apps.

0.7.1 (2026-12-22)

- Home lists everything Breakerbox has, not only what is plugged in by USB: the fans as one group with how many are connected, the AIO cooler with its pump speed, and the graphics card's lighting.
- The iCUE LINK System Hub now says Ready instead of Coming.

0.7.0 (2026-12-22)

- Lighting, Arrange: add a fan by hand (120 or 140 mm) for fans Breakerbox doesn't control yet, and remove it again. These are drawn in the case so the layout matches your PC.
- With no AIO pump, the processor is drawn in the case and the first fan lands on it, for an air cooler.
- A second way to identify a fan, for fans without lights: Spin up runs the picked fan at full speed and slows the others for about twelve seconds, then everything returns to its presets. The pump is left alone. Flash lights is the old Find.
- The large page titles are gone: the tab already says which page it is.
- Simpler wording on the Lighting page, and US spelling throughout the app and this changelog.

0.6.0 (2026-12-22)

- Lighting has the new look: a picture of the case with the pump, the graphics card and every fan where it sits, each ringed in the color it has. Click one to pick it; click the empty case for everything.
- Beside the case: for everything, the color (nine to click, or any other) and the brightness; for a picked fan or the pump, a color of its own; for the graphics card, its switch.
- Arrange, at the top right: drag a fan to where it really sits, drop it on another fan to swap the two, set it to 120 or 140 mm, and Find it (it lights alone). Where the fans sit is remembered.
- Far fewer words on the page.

0.5.0 (2026-12-22)

- Lighting: the graphics card. On an ASUS built NVIDIA card, a new Graphics card box on the Lighting page has a switch for Breakerbox to light the card in the page's color and brightness. It is off until you switch it on, and the card keeps its own effect until then.
- Nothing is saved on the card: switched off, or with Breakerbox closed, the card goes back to its own effect.
- Breakerbox leaves the card alone while ASUS's own lighting service (LightingService), Armoury Crate or iCUE is running, and says which one has it.
- If the card's lights can't be reached, for instance after an update of the graphics driver, the page says so and how to go back to ASUS's own software.
- This uses the library NVIDIA's own driver installs; Breakerbox ships nothing of NVIDIA's.

0.4.3 (2026-12-22)

- Quit and Open from the tray icon now reach Breakerbox the moment they are clicked, not at its next look. A window that is behind other windows (not only a minimized one) no longer holds Quit up: if it hasn't closed within about half a second, Breakerbox lets go of its devices and stops.

0.4.2 (2026-12-22)

- The window no longer has Windows' own title bar on top of Breakerbox's. The bar of tabs is the top of the window: drag it to move the window, double-click it to fill the screen, and its own Minimize, Maximize and Close buttons are at the far right. The window is resized from its edges and corners as before.

0.4.1 (2026-12-22)

- Fixed: Quit from the tray icon did nothing until the window was brought back up, when the window was minimized. Breakerbox now looks at the tray icon a few times a second whether or not its window is showing, and if the window can't close by itself within a second and a half, Breakerbox lets go of its devices and stops anyway.
- Open Breakerbox from the tray icon now brings a minimized window back up.

0.4.0 (2026-12-22)

- A new look, the first step of it. The pages are tabs along the top now (Home, Cooling, Lighting, with Look and About at the far end), on a darker background with thin edges round each panel.
- Home takes the place of the Devices page: the PC's temperatures down the left, each with a line of where it has been over the last minutes, and a card for each device with a drawing of what kind of thing it is. The drawings are Breakerbox's own plain shapes, not the makers' pictures.
- If the look was never changed from the first one ("Blocks"), Breakerbox moves to the new one by itself. A look you changed yourself is left alone, and so are saved looks.
- Cooling, Lighting, Look and About work as before inside the new frame; they get the new look in the steps that follow.

0.3.0 (2026-12-22)

- Lighting: a new page, and the start of the lighting stage. The fans and the cooler on the iCUE LINK hub no longer have to be dim white: choose one color for everything (with a color picker, or one click on White, Warm white, Red, Orange, Yellow, Green, Cyan, Blue or Purple) and how bright.
- Any fan, or the pump, can have a color of its own: tick it and pick.
- What you choose is kept across restarts and shows whenever Breakerbox is in charge of the hub. Until you choose, it stays white at 40%, as before.
- With a great many lights on one hub, brightness is held back however high it is set (to two thirds above 238 lights, less above 340), because the hub can only power so many at full. The page says when that is in force. Breakerbox counts every light on the hub for this, which is on the careful side.
- Find on the Cooling page now lights the chosen fan in its own color, not always white.

0.2.5 (2026-12-22)

- Cooling: the fans no longer vanish from the page when Breakerbox isn't in charge of the hub. Once Breakerbox has been in charge, it remembers the fans and the pump and goes on showing them, without readings, so they can be named and given presets at any time. Find is grayed out until Breakerbox is in charge.
- Before Breakerbox has ever been in charge, the page says why no fans are shown: it can't ask the hub what is on it while iCUE or its service has it.

0.2.4 (2026-12-22)

- Cooling: presets, in place of setting each fan's speed by itself. A preset is a named way of running a fan (what it goes by, with its curves), made once and given to as many fans as you like. Changing a preset changes every fan that has it.
- Each fan's tile has a list to choose its preset from, where the Set speed button was. "Steady speed" is the choice for none: 40% for a fan, 70% for the pump.
- A Presets list below the fans: New preset makes one, choosing one opens it beside the list to rename it, change what it goes by, drag its curve, or delete it. It says how many fans have it. Deleting one puts its fans back on the steady speed.
- Breakerbox begins with four presets to change or remove: Quiet and Balanced (by the coolant), GPU and CPU.
- Speeds set for single fans in 0.2.1 to 0.2.3 are not carried over; give those fans a preset.

0.2.3 (2026-12-22)

- Breakerbox now runs with Windows' permission (as administrator), so the processor's temperature is there without doing anything special, and stopping iCUE's service no longer asks each time. It is still one process named Breakerbox.
- An installed Breakerbox asks once: Windows shows its question the first time, and after that Breakerbox starts without one, including when it starts with Windows. It does this with a task in Windows' own task list, which the uninstaller removes again.
- A Breakerbox that isn't installed in a protected folder (the development version) is asked for at every start instead. A task that could start it unasked would hand Windows' permission to anything able to swap that file.
- Saying no to Windows' question still starts Breakerbox, without the processor's temperature.

0.2.2 (2026-12-22)

- The processor's temperature, on AMD Ryzen. Breakerbox reads it through AMD's own Ryzen Master Monitoring SDK, which you install yourself from AMD (Breakerbox carries none of AMD's files and installs nothing). It shows as CPU at the top of the Cooling and Devices pages, and a fan can follow it: "The processor" is a new choice in the speed editor, with its own curve. Fans follow it with its quick jumps smoothed out.
- AMD's kit only answers a program that was started with Windows' permission (as administrator). Started the ordinary way, Breakerbox has no processor reading; the editor says so, and a fan set to follow the processor runs at 70% until there is one.

0.2.1 (2026-12-22)

- Cooling: each fan and the pump can now follow a temperature instead of running at one steady speed. Set speed on a tile opens an editor: choose what it goes by (the graphics card, the coolant, the fan's own probe, or a steady speed) and drag the points of its curve. The temperature it goes by right now is shown beside the curve.
- A fan can go by more than one thing at once, and the highest speed wins: the graphics card and the coolant, say, or a curve with a steady speed it never drops below.
- Each tile says in a line what its fan goes by.
- What you set is kept for each fan by the fan itself, so it survives a restart and moving the fan to another port. A fan whose temperature can't be read runs at 70% until it can.

0.2.0 (2026-12-22)

- Cooling: a new page. Breakerbox can now run the fans and the pump on a Corsair iCUE LINK System Hub itself. It is off until you switch it on. Switched on, every fan runs at 40% and the pump at 70% for now (speeds that follow temperatures come next), and the lights are a plain dim white.
- Each fan and the pump has a tile with its speed, the speed it has been told, and its own temperature. The coolant's temperature is at the top.
- Find: lights one fan (or the pump) alone and turns the rest dark, so you can see in the case which one a tile belongs to. Lights back on puts them all back.
- Names: type a name on a tile and it stays with that fan, even if the fan is later plugged into another port.
- Safety: no fan is ever told less than 20%, the pump never less than 50%, and everything goes to full if the coolant reaches 50 °C.
- Breakerbox leaves the hub alone while iCUE has it, and hands the hub back at once if iCUE starts. Closing iCUE leaves its background service running, which still has the hub: the page says so and offers to stop that service (Windows asks for your permission), and to start it again afterwards.
- Breakerbox hands the fans back to the hub when it is quit, when cooling is switched off, and if the hub stops answering. After the PC sleeps it takes charge again by itself.

0.1.6 (2026-12-21)

- Devices page: closing iCUE leaves one of its background services running (Corsair Service), and that service can still reach Corsair's devices. Breakerbox now marks those devices "held by iCUE's service" and says so in a line at the top, instead of showing nothing. While iCUE itself is open they still say "held by iCUE".

0.1.5 (2026-12-21)

- An installer, Breakerbox Setup. It is Breakerbox's own, written in Rust like the rest, with no outside installer tool: one file with Breakerbox inside it, in Breakerbox's look. It asks where to install, whether you want a Desktop shortcut, and whether to start Breakerbox when it is done. It offers Program Files\Breakerbox, and any other folder can be chosen; Windows asks for its permission only when the folder needs it. Breakerbox is added to the Start menu and to Windows' list of installed apps.
- Updating: running a newer Setup offers the folder Breakerbox is already in. It asks the running Breakerbox to stop, puts the new version in its place, and leaves your settings alone.
- Setup won't install into a folder that already has other things in it, so it can never replace another program's files. It says so, and asks for an empty folder or for \Breakerbox added to the end.
- An uninstaller, started from Windows' list of installed apps. It asks first, stops Breakerbox, and removes exactly what Setup put on the PC and nothing else (it keeps a list). Start with Windows is switched off with it. Your settings and saved looks are kept unless you say to remove them too.
- Setup and the uninstaller ask a running Breakerbox to stop by signalling it. They never start a file to do it, and a Breakerbox running from another folder (the development version, say) is left running.
- package.cmd now makes both files in dist\0.1: Breakerbox Setup 0.1.5.exe, which installs it, and Breakerbox.exe, which runs without installing.

0.1.4 (2026-12-21)

- Start with Windows: a switch on the About page. Switched on, Breakerbox starts when you sign in and goes straight to the tray without opening its window. It is off until you switch it on.
- If Breakerbox ever crashes or stops answering after it has been running for a minute or more, Windows now starts it again by itself, in the tray.
- A release build command, package.cmd. It puts the release version in dist\0.1\Breakerbox.exe: one file that runs from anywhere. The installer comes later.

0.1.3 (2026-12-21)

- Look page: Glow. A soft halo in the accent color round every tile, from none (as it was) to strong.
- Look page: Size follows the window. Switched on, the whole interface grows and shrinks with the window, on top of the Interface size setting.

0.1.2 (2026-12-21)

- No command prompt is left open behind Breakerbox. The development start command's window shows the build and closes by itself as soon as Breakerbox has started; it stays only if the build fails, so the reason can be read. Breakerbox itself opens no command prompt in any build.

0.1.1 (2026-12-21)

- Spacing now lands on whole pixels at every step of the Spacing slider, so edges stay sharp. Before, most settings left things between two pixels, and the development version showed an orange "Unaligned" marker beside the temperature.
- The development start command now stops a Breakerbox that is still running before it builds the new one, so the Desktop shortcut can be used again without quitting first.

0.1.0 (2026-12-21)

The first version that starts. It doesn't control anything yet: it only looks at what is plugged in.
- One program, Breakerbox.exe, with its own icon, shown as one process named Breakerbox. It sits in the tray. The window opens from the tray icon, and closing the window leaves Breakerbox running. "Quit" is in the tray icon's menu and on the About page.
- Starting it a second time opens the window of the one already running instead of starting another.
- Devices page: every device found from the makers Breakerbox covers. Each is marked "Coming" until its own stage arrives, and "held by iCUE" (or G HUB, Wave Link, Camera Hub) while that app is running. The graphics card's temperature is shown live.
- Look page: the Blocks look, with dark and light modes, accent and second color, background, tile and text colors, corner roundness, spacing, text size and interface size. A look can be saved under a name and brought back.
- The window comes back where you left it, on the monitor you left it on.
- A development start command, run-dev.cmd.
