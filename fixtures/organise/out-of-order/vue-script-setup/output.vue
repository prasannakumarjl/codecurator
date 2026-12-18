<script setup lang="ts">
import {computed, onMounted, ref, watch} from 'vue'

import {useRoute} from 'vue-router'

import Badge from './Badge.vue'

const props = defineProps<{title: string; items: string[]}>()
const emit = defineEmits<{change: [boolean]}>()

const MAX = 10

const route = useRoute()

const open = ref(false)

const total = computed(() => props.items.length)

watch(open, (v) => emit('change', v))

onMounted(() => {
  console.log('mounted', route.path)
})

function toggle() {
  open.value = !open.value
}

defineExpose({toggle})
</script>

<template>
  <div class="card">
    <template v-if="open">{{ title }} ({{ total }})</template>
    <button @click="toggle">Toggle</button>
  </div>
</template>

<style scoped>
.card {
  padding: 8px;
}
</style>
