<script setup lang="ts">
import { EMAIL, LEGAL_DATE, REPOSITORY, TAOHQ } from '../site'
</script>

<template>
  <PaperPage
    title="Privacy"
    intro="What we get, why, who else sees it, and how you get rid of it. The short version: never your code."
    group="legal"
    figure="cloche"
    :date="LEGAL_DATE"
  >
    <h2>Who we are</h2>
    <p>
      KrakenCode is made by <a :href="TAOHQ">taohq</a> in India. This page is about the app and the website kraken.taohq.org.
      For anything about your data, write to <a :href="`mailto:${EMAIL}`">{{ EMAIL }}</a>.
    </p>

    <h2>What we never get</h2>
    <p>
      Your code, your chats, your prompts, your projects, your files, your keys, and the logins of your agents. They
      stay on your computer. We have no server that they could go through.
    </p>

    <h2>What we get</h2>
    <div class="table">
      <table>
        <thead>
          <tr>
            <th>What</th>
            <th>When</th>
            <th>Why</th>
          </tr>
        </thead>
        <tbody>
          <tr>
            <th>Your name, email, Google ID, and the address of your picture. Google also gives us sign-in tokens.</th>
            <td>Only if you sign in with Google</td>
            <td>To know who uses KrakenCode, and to show you your data</td>
          </tr>
          <tr>
            <th>Your IP address and the name of your browser or app</th>
            <td>With each sign-in</td>
            <td>To keep the sign-in safe, and to show you where you are signed in</td>
          </tr>
          <tr>
            <th>Usage: that the app was opened, and which views</th>
            <td>While “Send usage data” is on</td>
            <td>To see what is used</td>
          </tr>
          <tr>
            <th>Performance: memory, processor, freezes, start time, and how many agents run</th>
            <td>While “Send performance reports” is on</td>
            <td>To make the app faster</td>
          </tr>
          <tr>
            <th>Crashes: the error, and where in our code it happened</th>
            <td>While “Send crash reports” is on</td>
            <td>To fix what broke</td>
          </tr>
        </tbody>
      </table>
    </div>
    <p>
      Each report also has the version of the app, your kind of system, and a random ID that the app gave itself. If you
      are signed in, it has your account too. The app takes paths, addresses and quoted text out of a crash report
      before it sends it.
    </p>
    <p>
      The three switches are on when you install the app, and nothing is sent before you have answered the welcome page.
      Turn them off in <b>Settings → Improve KrakenCode</b>. “See what is sent” there shows every report, word for word.
    </p>

    <h2>Who else sees it</h2>
    <ul>
      <li><b>Vercel</b> runs this website, and sees the requests to it, with their IP addresses.</li>
      <li><b>Neon</b> runs our database.</li>
      <li><b>Google</b> signs you in, and knows that you signed in here.</li>
    </ul>
    <p>
      Their servers can be in another country than yours. We don't sell your data, and we don't share it for ads. We
      hand it over only if the law makes us.
    </p>

    <h2>Cookies</h2>
    <p>
      Signing in sets cookies that keep you signed in and protect the sign-in. There are no others: no ads, no
      analytics, no trackers.
    </p>

    <h2>How long we keep it</h2>
    <ul>
      <li><b>Your account</b> and the reports with your name: until you delete them.</li>
      <li><b>A sign-in</b> ends after seven days without use.</li>
      <li><b>Reports without a name:</b> there is no fixed end yet.</li>
      <li>
        <b>Your IP address when a report arrives:</b> only as a scrambled code, to stop floods of reports. It is cleared
        out once it is older than ten minutes and someone new sends one.
      </li>
    </ul>
    <p>Backups and logs of Vercel and Neon can keep a copy for a while longer, until they run out there.</p>

    <h2>See it, take it, delete it</h2>
    <p>
      Your <NuxtLink to="/account">account page</NuxtLink> shows all that we have with your name on it. You can download
      it or delete it there, at once and without asking us.
    </p>
    <p>
      We can't tell whose a report without a name is. To have yours deleted, copy the <code>deviceId</code> from “See
      what is sent” in the app, and email it to us. Depending on where you live, you can have more rights, such as to
      correct your data, to object, or to complain to your data protection authority. Write to us for any of them.
    </p>

    <h2>What the app talks to besides us</h2>
    <p>These happen between your computer and them, under their terms. We see none of it.</p>
    <ul>
      <li>
        <b>Your agents</b> send your prompts, and the code they read, to their makers, such as Anthropic or OpenAI.
      </li>
      <li>
        <b>GitHub</b> is asked for new versions of the app, until you turn that off, and for your pull requests and
        issues, with your own login.
      </li>
      <li><b>skills.sh</b> and GitHub, when you look for skills. The public list of agents, when you add one.</li>
      <li><b>Sarvam</b> gets what you say, only if you set up voice with your own key.</li>
      <li><b>Tool servers and web pages</b> that you add or open yourself.</li>
    </ul>

    <h2>Children</h2>
    <p>
      KrakenCode is not made for children under 13, and we don't knowingly keep data about them. If you think we do,
      write to us and we delete it.
    </p>

    <h2>Changes</h2>
    <p>
      When this page changes, the date at the top does too. The
      <a :href="`${REPOSITORY}/commits/master/www/app/pages/privacy.vue`">history of this page</a> is public.
    </p>
  </PaperPage>
</template>
