<template>
  <div class="card">
    <template v-if="open">{{ title }} ({{ total }})</template>
    <button @click="toggle">Toggle</button>
  </div>
</template>

<script setup lang="ts">
import {computed, onMounted, ref, watch} from 'vue'
import {useRoute} from 'vue-router'
import Badge from './Badge.vue'

function toggle() {
  open.value = !open.value
}

onMounted(() => {
  console.log('mounted', route.path)
})

const total = computed(() => props.items.length)

watch(open, (v) => emit('change', v))

const open = ref(false)

const route = useRoute()

const props = defineProps<{title: string; items: string[]}>()
const emit = defineEmits<{change: [boolean]}>()

const MAX = 10

defineExpose({toggle})
</script>

<style scoped>
.card {
  padding: 8px;
}
</style>
