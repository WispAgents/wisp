# The app on a phone and in a browser, compared with the ones before it

What the phone apps did when they were a web page in Capacitor, line by line, and what the native ones do (ADR-0229).
*Tried* says where: **sim** is the iPhone 18 Pro simulator with real taps, **browser** is Chrome with WebGPU at 1280 and
390 points wide, **build** means it compiles, its tests pass and nobody has run it.

| What it did | iPhone | Android |
|---|---|---|
| Sign in to wisp Cloud with GitHub or Google, in a browser over the app | tried (sim) against a test grid | build |
| Another grid's address | tried (sim) | build |
| Every computer of the account, and its own cloud computer | tried (sim) | build |
| Several accounts and computers, switching between them | tried (sim) | build |
| A computer over SSH: password once, then the phone's own key | tried (sim) against a throwaway sshd | build, and `TunnelTest` against one |
| A dropped line comes back by itself; a changed host key is refused until you trust it | tried (sim) | build, and `TunnelTest` |
| Letting this phone in by scanning a computer's code | the link in the code tried (sim); the camera needs a real phone | build |
| Keys on this phone: made here, imported | tried (sim) | build, and `KeysTest` |
| A note when a task ends or asks, with the app behind | tried (sim) on the lock screen | build |
| A note with the app closed | a push from the grid's relay, as before; a simulator gets none | no, as before: the app has to be running |
| A pressed note opens its task | tried (sim) | build |
| Links into the app: `wisp://`, `wisp+grid://`, `wisp+ssh://` | tried (sim): a task, the crew, a computer's code | build |
| Share something out of the app | tried (sim): Share a task, then Send… opens the phone's own sheet with its link | build |
| Share into wisp from another app | never had it | build |
| Photos, the camera, files | photos and files tried (sim); taking a picture needs a real phone | build |
| Dictation | tried (sim) with a recording in place of the microphone | build |
| A call with an agent (ADR-0242) | build; no call made on a phone yet | build; no call made on a phone yet |
| What you were writing survives the app being closed | tried (sim) | build |
| An update keeps computers, tokens and keys | tried (sim) over the app built from main: account, computers, the SSH computer, server keys and the phone's own key all kept | build, and `ComputersTest` reads the old app's records |
| Back: Android's gesture, a swipe from the left edge on an iPhone | tried (sim): it shuts what's open, then goes back a page | build |
| Swipes: the list, the panel beside a task, a task's row, a sheet (ADR-0259) | tried (sim): each follows the finger, and Back from the edge still works | build |
| Menus | a sheet from the bottom with 48-point rows; tried (sim) | build |

In a browser: links and Back and Forward, copy, cut and paste, dictation, a call, files, sign-in through a grid, and today's page
for a browser without WebGPU, tried in Chrome. Safari's engine on a Mac draws the app too (first screen in 0.44 s). Safari
in Apple's simulator has no graphics card for WebGPU and gets the page that says what wisp needs; Safari on a real iPhone and Firefox are untried.
