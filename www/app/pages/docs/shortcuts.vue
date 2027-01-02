<script setup lang="ts">
/** As in src/features/settings/shortcuts.ts of the app. */
const GROUPS = [
  {
    name: 'Everywhere',
    keys: [
      ['Show or hide the left sidebar', '⌘B', 'Ctrl+B'],
      ['Show or hide the right sidebar', '⌥⌘B', 'Ctrl+Alt+B'],
      ['Find or open an app of the right sidebar', '⌘J', 'Ctrl+Shift+J'],
      ['Start speaking, or finish', '⇧⌘D', 'Ctrl+Shift+D'],
      ['Open settings', '⌘,', 'Ctrl+,'],
      ['Make the app larger', '⌘+', 'Ctrl++'],
      ['Make the app smaller', '⌘-', 'Ctrl+-'],
      ['App at its normal size', '⌘0', 'Ctrl+0'],
    ],
  },
  {
    name: 'Go to',
    keys: [
      ['Agent', '⌘1', 'Ctrl+1'],
      ['Graph', '⌘2', 'Ctrl+2'],
      ['Changes', '⌘3', 'Ctrl+3'],
      ['Web', '⌘4', 'Ctrl+4'],
      ['Terminal', '⌘5', 'Ctrl+5'],
      ['Editor', '⌘6', 'Ctrl+6'],
    ],
  },
  {
    name: 'In a chat',
    keys: [
      ['Stop the reply', 'Esc', 'Esc'],
      ['Go between your messages', '⌥↑ or ⌥↓', 'Alt+↑ or Alt+↓'],
    ],
  },
  {
    name: 'Editor',
    keys: [
      ['Find a file in the project', '⌘P', 'Ctrl+P'],
      ['Search in the project', '⇧⌘F', 'Ctrl+Shift+F'],
      ['Find in the open file', '⌘F', 'Ctrl+F'],
      ['Replace in the open file', '⌥⌘F', 'Ctrl+H'],
      ['Go to a line', '⌃G', 'Ctrl+G'],
      ['Save the open file', '⌘S', 'Ctrl+S'],
      ['Close the open file', '⌘W', 'Ctrl+W'],
      ['Wrap long lines', '⌥Z', 'Alt+Z'],
      ['Markdown as a page or as text', '⇧⌘V', 'Ctrl+Shift+V'],
    ],
  },
  {
    name: 'Terminal',
    keys: [
      ['New terminal', '⌘T', 'Ctrl+Shift+T'],
      ['Close terminal', '⌘W', 'Ctrl+Shift+W'],
      ['Go to terminal 1 to 9', '⌥⌘1 to ⌥⌘9', 'Ctrl+Shift+1 to 9'],
      ['Find in the output', '⌘F', 'Ctrl+Shift+F'],
      ['Clear the terminal', '⌘K', 'Ctrl+Shift+K'],
    ],
  },
  {
    name: 'Web pages',
    keys: [
      ['Address bar', '⌘L', 'Ctrl+L'],
      ['New page', '⌘T', 'Ctrl+T'],
      ['Close the page', '⌘W', 'Ctrl+W'],
      ['Reload', '⌘R', 'Ctrl+R'],
      ['Back or forward', '⌘[ or ⌘]', 'Ctrl+[ or Ctrl+]'],
    ],
  },
]
</script>

<template>
  <PaperPage
    title="Shortcuts"
    intro="Everything works with the keyboard. The app lists these too, in Settings → Shortcuts."
    group="docs"
    figure="keys"
  >
    <template v-for="group in GROUPS" :key="group.name">
      <h2>{{ group.name }}</h2>
      <div class="table">
        <table class="keys">
          <thead>
            <tr>
              <th>Action</th>
              <th>Mac</th>
              <th>Windows and Linux</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="[action, mac, other] in group.keys" :key="action">
              <th>{{ action }}</th>
              <td>
                <kbd>{{ mac }}</kbd>
              </td>
              <td>
                <kbd>{{ other }}</kbd>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
    </template>
  </PaperPage>
</template>

<style scoped>
.keys {
  table-layout: fixed;
  min-width: 480px;
}

.keys th:first-child {
  width: 46%;
}
</style>
