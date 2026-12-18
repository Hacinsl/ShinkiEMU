-- IDs are opaque strings. Never round-trip them through Luau numbers.
return {
    translate = function(batch, config)
        if #batch.items > 1 and config.translate_names ~= false then
            return core["host.translate"]({items = batch.items})
        end
        local result = {}
        for _, item in ipairs(batch.items) do
            local text = item.text
            if not (item.kind == 2 and config.translate_names == false) then
                text = core["host.translate"]({ text = text, kind = item.kind, speaker = item.speaker })
            end
            result[item.id] = text
        end
        return result
    end
}
