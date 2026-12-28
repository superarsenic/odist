local function towards(place)
    local words, goal = place.words, place.data.goal
    if not words then
        return "Counting…"
    end
    return if goal then `{words} of {goal} words` else `{words} words`
end

local function rows(title, place)
    local words, goal = place.words, place.data.goal
    return odist.section(title),
        odist.text(towards(place)),
        if words and goal then odist.progress(words / goal, towards(place)) else false,
        odist.number("Word goal", goal, function(typed)
            place.data.goal = if typed and typed > 0 then math.floor(typed) else nil
        end)
end

odist.tab("Goals", function()
    local shown = {}
    if odist.chapter then
        for _, row in { rows("Chapter", odist.chapter) } do
            table.insert(shown, row)
        end
    end
    for _, row in { rows("Project", odist.project) } do
        table.insert(shown, row)
    end
    return shown
end)

odist.status(function()
    return if odist.chapter and odist.chapter.data.goal then towards(odist.chapter) else nil
end)

odist.command("show", "Writing goals", function()
    odist.showTab()
end)
