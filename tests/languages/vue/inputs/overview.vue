<script setup lang="ts">
import { computed, ref } from 'vue'

const { labelAttr = 'aria-label' } = defineProps<{ labelAttr?: string }>()
interface Scale { step: number }
const scale: Scale = { step: 0.5 }
const [celsiusUnit, fahrenheitUnit] = ['°C', '°F']
const ratio = 9.0 / 5
function convert(value: number) { return value * ratio + 32 }
const celsius = ref<number>(20)
const fahrenheit = computed(() => convert(celsius.value))
</script>

<template>
  <form @reset.prevent="celsius = 20">
    <label>
      {{ celsius }} {{ celsiusUnit }}
      <input v-model.number="celsius" type="range" :step="scale.step" min="-40" max="60"
             :[labelAttr]="'Degrees Celsius'" />
    </label>
    <output :class="{ frost: celsius <= 0 }">{{ fahrenheit.toFixed(1) }} {{ fahrenheitUnit }}</output>
    <button type="reset">Reset</button>
  </form>
</template>

<style scoped>
.frost { color: steelblue; }
</style>
