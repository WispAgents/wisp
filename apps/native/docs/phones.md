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
| A pressed note opens its task | @NOTE@ | build |
| Links into the app: `wisp://`, `wisp+grid://`, `wisp+ssh://` | @LINK@ | build |
| Share something out of the app | @SHARE@ | build |
| Share into wisp from another app | never had it | build |
| Photos, the camera, files | photos and files tried (sim); taking a picture needs a real phone | build |
| Dictation | tried (sim) with a recording in place of the microphone | build |
| What you were writing survives the app being closed | tried (sim) | build |
| An update keeps computers, tokens and keys | @UPDATE@ | build, and `ComputersTest` reads the old app's records |

In a browser: links and Back and Forward, copy, cut and paste, dictation, files, and today's page for a browser without
WebGPU.
