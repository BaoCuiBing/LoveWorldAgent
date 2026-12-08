<template>
    <div class="bt-root">
        <Tabs v-model="tab">
            <TabsList>
                <TabsTrigger value="browser">浏览器</TabsTrigger>
            </TabsList>
            <TabsContent value="browser" class="bt-content"><BroweringEdit @open-browser="onOpenBrowser" /></TabsContent>
        </Tabs>
    </div>
</template>

<script setup>
import { ref } from 'vue'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '../../components/shadcn_ui/ui/tabs'
import BroweringEdit from './built_tool_frames/BroweringEdit.vue'
const emit = defineEmits(['open-browser'])
const onOpenBrowser = (payload) => emit('open-browser', payload)
const tab = ref('browser')
</script>

<style scoped>
.bt-root { display: flex; flex-direction: column; gap: 12px; }
.bt-content { margin-top: 14px; }
</style>