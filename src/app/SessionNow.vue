<script setup lang="ts">
import { computed } from "vue";
import { newsOf, replyAtWork, type Message } from "../features/chat/conversation";

/** What the agent of a session does now. By itself, because it changes with each word and the whole list must not. */
const { messages } = defineProps<{ messages: readonly Message[] }>();

const news = computed(() => {
  const reply = replyAtWork(messages);
  return reply ? newsOf(reply) : "";
});
</script>

<template>
  <span>{{ news }}</span>
</template>
