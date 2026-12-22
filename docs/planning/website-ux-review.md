# OpenWebHMI website review · 2026-12-22

**Make it easy to try a machine, see what was tested and take the demo offline.** The existing simulation is the strongest evidence on the site. Keep the pre-alpha label, the real screen previews and the no-account path.

I checked the public HTML and the Astro source. The [homepage](https://openwebhmi.com/) offers three hero actions. The [guide](https://openwebhmi.com/demo/) and [download page](https://openwebhmi.com/download/) link to the demo ZIP, which returned HTTP 200 with a ZIP content type. The [simulation](https://openwebhmi.com/play/) includes a Designer starter download but no direct link to that ZIP. These are page observations. No visitor analytics, performance scores or conversion estimates were available.

## First release

1. **Give the homepage one primary action.** In [index.astro](../../apps/website/src/pages/index.astro), lead with the operator's task. Keep the GitHub link in the existing navigation. Put the source build link with the engineering information.

   > **Build machine screens that operators can run in a browser.**<br>
   > Try an inspection cell, trace a rejected part and recover from a simulated jam. No PLC, account or installation required.<br>
   > **Run the demo** · Get the offline ZIP

   Keep “Open-source SCADA/HMI · Pre-alpha” above the headline. Pair it with one legible screen from the current build. On phones, use a crop that shows the operating state, part ID and result. Move the overlapping laptop and phone previews in [DeviceStage](../../apps/website/src/components/DeviceStage.astro) below the first action if they make the screen hard to read.

2. **Close the gap between trying and keeping the demo.** Give [the browser preview toolbar](../../apps/runtime-web/src/cell/Cell.tsx) a website-only “Download offline demo ZIP” link. Label the existing export “Designer profile JSON”. Keep both outside machine controls. [Play](../../apps/website/src/pages/play.astro) serves the same packaged HTML as the offline entry. Render the ZIP link only on the hosted demo so the extracted copy works without the network. Preserve the script integrity policy.

3. **Make [Download](../../apps/website/src/pages/download.astro) answer “Which file do I need?”** Put “Download offline demo ZIP” first, followed by “Extract and open index.html”. Give engineers a separate “Build gateway and Designer” path with prerequisites. Move the brochure to a text link. Explain next to the ZIP that it contains separate controller examples, and that using the browser simulation requires no controller download.

## Next release

- **Move proof above the 13-layout gallery.** Show three compact rows with links to evidence. “Browser simulation · fictional inspection data”, “[EtherNet/IP](https://openwebhmi.com/demo/#assembly) · 59 signals including six Operator requests”, “[OPC UA](https://openwebhmi.com/demo/#opcua) · 53 read-only signals”. The latter two refer to the existing CompactLogix bench kits with simulated equipment. Give any new station its own validation label. A successful source import, a simulator run and a physical controller test establish different things.
- **Shorten the route to a result.** In [demo.astro](../../apps/website/src/pages/demo.astro), move “Try a shift” ahead of build instructions. Give each step a visible result, for example “Select Stop, Manual, then Single cycle. Inspected increases by one.” Move stack details and post-v1 concepts out of the homepage's main reading path. Keep a short dated list of validated milestones with links, an explicit list of open checks and a link to the roadmap.
- **Polish the controls people actually use.** Apply the same blue primary action, type scale, focus ring and pressed treatment to launch, gallery and download controls. Aim for at least 48 CSS pixels of hit area on primary actions, with room between them. Use hover only for pointing devices and honor reduced motion. Keep normal screens neutral and reserve alarm colors for actual status examples.

## Acceptance checks

- At 390, 768 and 1920 CSS pixels wide, use touch and keyboard to launch the demo, run a single cycle and find the ZIP without returning home. Verify the JSON export remains distinct. Extract the ZIP, disconnect the network and repeat the cycle.
- Ask a controls engineer and an operator to identify what is simulated, which kit permits commands and whether an installer exists. Record task completion and wrong turns in a moderated session. No background telemetry is needed.
- Check production screenshots against the packaged demo, confirm keyboard focus is visible and test the main links in the built site. Use [Web Vitals](https://web.dev/articles/vitals) as targets where field data is available. At the 75th percentile aim for LCP ≤ 2.5 s, INP ≤ 200 ms and CLS ≤ 0.1. Report lab results separately.

## Design sources and tradeoffs

[Flowout](https://www.flowout.com/blog/saas-landing-page-design), [Stan Vision](https://www.stan.vision/journal/saas-website-design) and [Plinth](https://plinthstudio.dev/saas-landing-page-best-practices) support showing the product early and making the next action clear. Replace sales forms, personalization and unverified claims with reproducible bench evidence. [Laws of UX](https://lawsofux.com/) and [Nielsen Norman Group](https://www.nngroup.com/articles/how-users-read-on-the-web/) inform the shorter choices, descriptive headings and grouped tasks.

Use [Apple HIG](https://developer.apple.com/design/human-interface-guidelines/) as a visual reference and [Material 3](https://developer.android.com/develop/ui/compose/designsystems/material3) for type and color roles. The 48 CSS pixel goal is a web design choice inspired by [Android touch guidance](https://developer.android.com/guide/topics/ui/accessibility/apps). Check the physical target on the intended panel. Borrow pointer-specific feedback from [Rauno Freiberg](https://github.com/raunofreiberg/interfaces) and use the [Front-End Checklist](https://github.com/thedaviddias/Front-End-Checklist) for pre-release checks.
