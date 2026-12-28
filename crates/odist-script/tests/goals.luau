local function grouped(number)
	local text = tostring(math.floor(number))
	local rest
	repeat
		text, rest = string.gsub(text, "^(%d+)(%d%d%d)", "%1,%2")
	until rest == 0
	return text
end

local function written(place)
	local words, goal = place.words, place.data.goal
	if not words then
		return "Counting…"
	elseif goal then
		return `{grouped(words)} of {grouped(goal)} words`
	elseif words == 1 then
		return "1 word"
	end
	return `{grouped(words)} words`
end

local function show(rows, title, place, step)
	local words, goal = place.words, place.data.goal
	table.insert(rows, odist.section(title))
	table.insert(rows, odist.text(written(place)))
	if words and goal then
		table.insert(rows, odist.progress(words / goal, written(place)))
	end
	table.insert(rows, odist.number("Word goal", goal, function(typed)
		place.data.goal = typed
	end, step))
end

odist.tab("Goals", function()
	local rows = {}
	if odist.chapter then
		show(rows, "Chapter", odist.chapter, 100)
	end
	show(rows, "Project", odist.project, 1000)
	return rows
end)

odist.status(function()
	local chapter = odist.chapter
	if not chapter or not chapter.words or not chapter.data.goal then
		return nil
	end
	return `{math.floor(100 * chapter.words / chapter.data.goal)}% of goal`
end)

odist.command("show", "Writing goals", function()
	odist.showTab()
end)
