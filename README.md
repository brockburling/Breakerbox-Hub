Breakerbox Hub

One small Windows app for your fans, lights, mouse, keyboard, camera and sound. It takes the place of Corsair iCUE, Logitech G HUB, Elgato Wave Link and Elgato Camera Hub on the hardware it supports, without the bloat. No account, no telemetry, and it never goes online.

It is in daily use on one PC. Support for hardware beyond that was built from public documentation, and the lists below say what has been tried and what hasn't.

Hardware it works with

- Fans, pump and their lights on a Corsair iCUE LINK System Hub
- Corsair LS100 light strips and K70 RGB PRO keyboard
- Corsair memory lights, on AMD motherboards
- Logitech Lightspeed mice, and the light on a POWERPLAY mat (tried with a mouse on POWERPLAY)
- Fans on the motherboard's own headers, on most boards with a Nuvoton or ITE fan chip (new)
- NVIDIA graphics cards: temperature and fans, and the lights on some cards (seen working on one RTX 4080)
- ASRock motherboard lights on boards that use Polychrome over USB (seen working on an X670E Steel Legend)
- Most microphones and outputs. Made with an Elgato Wave:3
- Most webcams, for the settings each one offers. Made with an Elgato Facecam
- Android phones as a camera, with IP Webcam or DroidCam. The free DroidCam puts its watermark on HD video

Built from public documentation, and not tried on real ones yet

- Lights on anything that follows Windows Dynamic Lighting, and on over 550 devices from Razer, SteelSeries, HyperX, Roccat, Turtle Beach, ASUS, Corsair, Cooler Master, Cherry, Glorious and Redragon, keyboards that use VIA, budget keyboards with EVision or Sonix boards, Logitech gear, and Gigabyte motherboards
- Lights on Corsair Lighting Node Pro and Core, Commander Pro and LT100, and Lian Li Uni Hub SL V2, AL V2 and SL-Infinity
- Akko, MonsGeek, Epomaker, YUNZII, Attack Shark and other keyboards built on RongYuan boards, by cable, in one color
- ASUS motherboard lights, on boards with Aura over USB
- NZXT Kraken coolers, Smart Devices and RGB & Fan Controllers, when there is no Corsair hub
- Fans on a Corsair Commander Pro, Commander Core, Commander Core XT or Commander ST, and the lights on the Core ones, when there is no iCUE LINK hub (new)
- WLED strips, Govee lights and Philips Hue rooms on your home network (new)
- The lights on a fifine AM8 Pro microphone (new)
- Pointer speed, report rate and battery on over 100 Razer mice (new)
- Buttons, pointer speeds, report rate and profiles of the Redragon M908 Impact, saved in the mouse (new)
- A Razer Tartarus V2's keys given other jobs, with layouts read in from Razer Synapse 3 (new). Needs the driver Razer Synapse installs, and Synapse closed
- AMD graphics cards: temperature and fans
- Headsets from SteelSeries (Arctis 1, 7, 7+, 9 and Nova families), Logitech, Corsair (Void, HS70, HS80 Max, Virtuoso Max) and HyperX (Cloud II and Alpha Wireless, III, III S, Flight)
- Xbox, PS4 and PS5 controllers, the Xbox Adaptive and PlayStation Access controllers, and other game controllers Windows lists, with the real button names of over 860 of them
- Intel processor temperature
- Elgato Stream Decks
- MIDI keyboards, pads and knobs
- iPhones as a camera, with DroidCam

What it does

Cooling
- Customizable speeds or curves for each fan and the pump
- Curves that follow your graphics card, processor, coolant or a fan's own sensor
- Graphics card fan control
- Motherboard fan control (new)
- Import curves from iCUE and Fan Control

Lighting
- One color or effect across your whole PC, arrangeable on a PC representation
- Customize any part, down to single keys, including custom effects
- Lights that follow the colors on your screen, or light up where you press a key (new)
- WLED, Govee and Philips Hue lights on your home network can follow along (new, not tried on real lights yet)
- Import layers, scenes, and lighting from iCUE

Mouse and keyboard
- Pointer speeds, report rate, battery and the profiles, storable in the mouse memory
- Remap any mouse button, and swap keyboard keys
- More than one mouse at a time, each with its own settings and lights

Headset and controllers (new, not tried on real hardware yet)
- Sidetone, battery, auto-off and equalizer for many SteelSeries, Logitech, Corsair and HyperX headsets
- Remap buttons of an Xbox, PS4 or PS5 controller, a Stream Deck or a MIDI device
- Works with the Xbox Adaptive Controller and PlayStation Access controller too

Sound
- Microphone effects with voice cleanup, noise gate, compressor, de-esser, EQ, limiter and VST3 plugins
- Separate volume and effects for your game, voice chat, music and more
- New games start at half volume, or whatever you set, so they don't blow your ears out
- A mixer for what you hear, what your friends hear and what goes to your stream
- A soundboard with categories and shortcuts
- Share your whole screen without people hearing themselves back in screenshares such as Discord
- A second output that takes over when your headphones are disconnected or your wireless headset is switched off (new)

Camera
- Effects such as color looks, background blur, or a picture behind you
- Use an iPhone or Android phone as a camera with DroidCam or IP Webcam (new, not tried on an iPhone yet)

The app
- No account, no telemetry, and it never goes online
- One process in the tray
- See which apps start with Windows and what each one costs at startup and right now, and turn them on or off (new)
- A short walk-through the first time you open it
- Colors, shape and size you can change
- Settings backups, by hand or automatically
- Notifications for low batteries and hot parts
- Undo for almost any change, with a list of the last 50
- Profiles for sound, lights, cooling and more, to switch all at once, by hand, by shortcut or at a time of day
- A log of the devices it finds, errors and slowdowns, kept on your PC for tracking down a problem

What it needs

- Windows 10 or 11, 64-bit. On Windows 10, Breakerbox Camera works in 64-bit apps like Discord, OBS and most browsers, but not in Windows' own Camera app
- Administrator permission. The About page says what it is used for
- For the microphone and sound channels: usbip-win2, a free, open driver. The Sound page offers to install it the first time you want your microphone there. Restart the PC after it is installed
- For processor temperature (AMD and Intel), memory lights and motherboard fans: PawnIO, a signed driver. Setup offers it, and you can leave it out. On AMD, AMD's Ryzen Master Monitoring SDK works for the temperature instead
- Background blur works on any PC and uses the processor. With an NVIDIA RTX card and NVIDIA's video effects installed, the graphics card does it instead
- On Windows N editions: Microsoft's Media Feature Pack, a free optional feature in Windows' settings

Good to know

- Close iCUE, G HUB, Razer Synapse, Wave Link or Camera Hub before using Breakerbox on the same device. Two apps can't share it
- A keypad such as a Razer Tartarus sends ordinary keys, and only a driver inside Windows can tell one keyboard's keys from another's. Breakerbox installs no such driver: for a Tartarus V2 it uses the one Razer Synapse leaves on the PC, so the keypad's keys can only be given other jobs on a PC that has had Synapse installed
- About lists the extra drivers on your PC, each with a button to uninstall it
- Breakerbox never touches a game. Drivers are another matter: FACEIT's anti-cheat won't start while PawnIO is installed. If you play games with anti-cheat, try each one after installing a driver
- Setup isn't signed, so Windows may warn you the first time you open it
- Breakerbox controls real fans. It hands them back to the hub when it closes, but keep an eye on your temperatures at first

Privacy

There is no account and nothing is collected. Breakerbox never goes online. If you add a phone as a camera, it connects to that phone on your own network and nowhere else. The few links it has open in your own browser.

Lights on your home network are off until you switch them on. Breakerbox then talks to those lights directly, by their addresses on your home network, and refuses any address outside a home network.

Two lighting effects look at more than the clock, and only while you use them. "Screen colors" asks Windows for a tiny copy of your main screen a few times a second and keeps only a handful of colors from it. "Key presses" learns where on the keyboard a key was pressed, never which key, and forgets it a second later. Neither is saved or sent anywhere.

The log lists devices, errors and slow moments. It holds no serial numbers, nothing you type and nothing you say, and it stays in Breakerbox's settings folder on your PC.

Planned

- Linux

Not tested yet

These are built, but nobody has fully tried them on real hardware:

- Everything in the "not tried on real ones yet" list above. If you have one, please say how it goes
- Redragon mice keep their color in their own memory, so they only get a steady one
- Mouse buttons remapped live, in games and after sleep. Some games may ignore them
- Everything after the PC sleeps and wakes
- Windows 10, and Breakerbox Camera on it
- Motherboard fan headers. Reading the speeds was tried on one ASRock board, and setting them hasn't been tried yet
- Installing usbip-win2 from the Sound page, and taking a driver off again from About
- Background blur on a PC with AMD or Intel graphics. It was only tried on test pictures
- Quitting or updating while a game plays through a channel
- The warnings when an app uses the unfiltered microphone or camera
- Temperature warnings with something really too hot
- The graphics card's fans following a curve for a long time
- Lighting layers on every kind of light, and iCUE profiles with single-key lighting
- Motherboards other than the ASRock X670E Steel Legend
- Mixes playing on two outputs at once
- Sound while the processor is completely full. It could crackle before 0.68, and the fix hasn't been tried under a real load
- Soundboard shortcuts inside a game
- Going back to a settings backup on a PC in daily use (tried with test settings only)
- VST3 plugins other than TDR Nova

Building it

You need Rust and Microsoft's C++ build tools. run-dev.cmd builds and starts it. package.cmd makes the installer and puts it in the dist folder. The usbip-win2 installer isn't in this source: third_party/usbip/ABOUT.txt says where to get it and where to put it. Without it, Setup just doesn't offer it.

License

MIT. See LICENSE. THIRD-PARTY.txt lists the work of others it uses.
Changes are in CHANGELOG.md.
