<script setup lang="ts">
import { EMAIL, LEGAL_DATE } from '../site'
</script>

<template>
  <PaperPage
    title="Copyright and DMCA"
    intro="If something of ours uses your work without permission, tell us, and we look at it."
    group="legal"
    figure="sheets"
    :date="LEGAL_DATE"
  >
    <h2>What we can take down</h2>
    <p>
      What is on this website, in the KrakenCode app, and in its repository. We don't host what people make with
      KrakenCode: their projects are on their own computers, or wherever they publish them.
    </p>
    <p>
      The source and the installers are on GitHub, so you can also use
      <a href="https://docs.github.com/en/site-policy/content-removal-policies/dmca-takedown-policy"
        >GitHub's own process</a
      >
      for those.
    </p>

    <h2>Send a notice</h2>
    <p>
      Write to <a :href="`mailto:${EMAIL}?subject=DMCA%20notice`">{{ EMAIL }}</a> with the subject “DMCA notice”. Put
      in:
    </p>
    <ol>
      <li>The work that is yours, and where it can be seen.</li>
      <li>The exact address, file or screen of ours that uses it.</li>
      <li>Your name, postal address, phone number and email.</li>
      <li>
        This statement: “I have a good faith belief that the use of the material is not authorized by the copyright
        owner, its agent, or the law.”
      </li>
      <li>
        This statement: “The information in this notice is accurate, and under penalty of perjury, I am the copyright
        owner or authorized to act for the owner.”
      </li>
      <li>Your signature. Your typed full name is enough.</li>
    </ol>

    <h2>What happens then</h2>
    <p>
      We read each notice. If it is complete and right, we remove the material or fix its credit, and tell you. If it
      came from a contributor, we tell them too, and pass your notice on to them.
    </p>

    <h2>If yours was removed by mistake</h2>
    <p>Send a counter-notice to the same address, with:</p>
    <ol>
      <li>What was removed, and where it was.</li>
      <li>Your name, postal address, phone number and email.</li>
      <li>
        This statement: “Under penalty of perjury, I have a good faith belief that the material was removed by mistake
        or misidentification.”
      </li>
      <li>
        That you accept the jurisdiction of the federal court of your district in the United States or, if you live
        elsewhere, of any district where we can be found, and that you accept legal papers from whoever sent the notice.
      </li>
      <li>Your signature.</li>
    </ol>
    <p>
      We pass it on to whoever sent the notice. If they don't tell us within 10 to 14 business days that they went to
      court, we can put the material back.
    </p>

    <h2>Before you send one</h2>
    <p>
      Someone who knowingly sends a false notice can be liable for the damage. We stop taking contributions from people
      who infringe again and again. Missing a credit, or the wrong license? A plain email is enough, and we will fix it.
    </p>
  </PaperPage>
</template>
