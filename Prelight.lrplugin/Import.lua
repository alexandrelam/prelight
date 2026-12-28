local Tasks = import "LrTasks"
local Dialogs = import "LrDialogs"
local Files = import "LrFileUtils"
local Paths = import "LrPathUtils"
local Application = import "LrApplication"

-- Parse plain data only. Never load the selected file as Lua.
local function parse(content)
    local mode
    local label, groups, order, paths = nil, {}, {}, {}
    for line in content:gmatch("[^\r\n]+") do
        if not label then
            mode, label = line:match("^Prelight\t2\t(%a+)\t([^\t]+)$")
            assert(not mode or mode == "stars" or mode == "sets", "Invalid import mode.")
            label = label or assert(line:match("^Prelight\t1\t([^\t]+)$"), "Unknown Prelight format.")
        else
            local grade
            if mode then
                grade, line = line:match("^([0-5?])\t(.+)$")
                assert(grade, "Invalid rating.")
            end
            local id, flag, raw, jpg = line:match("^(%d+)\t(%a+)\t([^\t]*)\t([^\t]*)$")
            assert(id and (flag == "pick" or flag == "take") and (raw ~= "" or jpg ~= ""), "Invalid entry.")
            assert(id ~= "0" or (mode and flag == "take"), "Invalid single.")
            if not groups[id] then
                groups[id] = { photos = {}, id = tonumber(id) }
                order[#order+1] = groups[id]
            end
            for _, path in ipairs({raw, jpg}) do
                if path ~= "" then
                    assert(not paths[path], "Duplicate photo path.")
                    paths[path] = true
                end
            end
            local group = groups[id]
            if flag == "pick" then
                assert(not group.pick, "Multiple picks for a group.")
                group.pick = true
            end
            group[#group+1] = { raw = raw, jpg = jpg, grade = grade, pick = flag == "pick" }
        end
    end
    assert(#order > 0, "No groups found.")
    for _, group in ipairs(order) do
        assert(group.id == 0 or (group.pick and #group >= 2), "Incomplete group.")
    end
    return label, order, mode
end

local function run()
    local files = Dialogs.runOpenPanel {
        title = "Choose a Prelight groups file",
        canChooseFiles = true, canChooseDirectories = false,
        allowsMultipleSelection = false, fileTypes = { "prelight" },
    }
    if not files or not files[1] then return end
    local label, groups, mode = parse(assert(Files.readFile(files[1])))
    local catalog = Application.activeCatalog()
    local picks, takes, missing, matched = {}, {}, 0, 0
    local first, keepers, alternatives, pending, ratings = {}, {}, {}, {}, {}
    local count = 0
    for _, group in ipairs(groups) do
        if group.id > 0 then count = count + 1 end
        for _, entry in ipairs(group) do
            local photo, path = nil, entry.raw
            if path ~= "" then photo = catalog:findPhotoByPath(path) end
            if not photo and entry.jpg ~= "" then
                path = entry.jpg
                photo = catalog:findPhotoByPath(path)
            end
            if photo then
                if entry.pick then group.pickName = Paths.leafName(path) end
                group.photos[#group.photos+1] = photo
                if group.id > 0 then
                    local list = entry.pick and picks or takes
                    list[#list+1] = photo
                end
                local n = tonumber(entry.grade) or 0
                if entry.grade == "?" then pending[#pending+1] = photo end
                if n >= 4 then first[#first+1] = photo end
                if n >= 2 then keepers[#keepers+1] = photo end
                if n >= 1 and n <= 3 then alternatives[#alternatives+1] = photo end
                if mode == "stars" and n > 0 then ratings[#ratings+1] = {photo, n} end
                matched = matched + 1
            else
                missing = missing + 1
            end
        end
    end
    if missing > 0 then
        Dialogs.message("Some photos are missing from this catalog",
            string.format("%d found, %d missing. Import the original folder using Add, without moving or renaming files. Then try again. No collections were created.", matched, missing), "warning")
        return
    end
    local summary = string.format("%d groups, %d best shots and %d other takes.\n\nThis creates a new collection set. Files, ratings and existing collections stay unchanged.", #groups, #picks, #takes)
    if mode then
        summary = string.format("%d photos, %d groups, %d to review. Create a new collection set.\n\n", matched, count, #pending)
            .. (mode == "stars" and "Apply suggested stars to unrated photos only. Existing ratings are preserved." or "Ratings stay unchanged.")
    end
    if Dialogs.confirm("Prelight · " .. label, summary, "Create collections", "Cancel") ~= "ok" then return end
    -- Let the SDK commit each new parent before creating its children.
    local set, sub, created
    catalog:withWriteAccessDo("Create Prelight set", function()
        local base = "Prelight - " .. label
        set = catalog:createCollectionSet(base, nil, false)
        local suffix = 2
        while not set and suffix <= 999 do
            set = catalog:createCollectionSet(base .. " (" .. suffix .. ")", nil, false)
            suffix = suffix + 1
        end
        assert(set, "Could not create collection set.")
    end)
    local function collection(name, parent, photos)
        local target = assert(catalog:createCollection(name, parent, false), "Could not create collection.")
        if #photos > 0 then target:addPhotos(photos) end
        return target
    end
    catalog:withWriteAccessDo("Create Prelight picks", function()
        if count > 0 then
            created = collection("Best shots", set, picks)
            collection("Other takes", set, takes)
            sub = assert(catalog:createCollectionSet("Groups", set, false), "Could not create Groups.")
        end
        if mode then
            created = collection("Edit first", set, first)
            collection("Keepers", set, keepers)
            collection("Alternatives", set, alternatives)
            local review = collection("Needs review", set, pending)
            if #first == 0 and #pending > 0 then created = review end
        end
    end)
    catalog:withWriteAccessDo("Import Prelight groups", function()
        for _, group in ipairs(groups) do
            if group.id > 0 then
                collection(string.format("%04d - %s", group.id, group.pickName), sub, group.photos)
            end
        end
        for _, item in ipairs(ratings) do
            local photo = item[1]
            if (photo:getRawMetadata("rating") or 0) == 0 then
                photo:setRawMetadata("rating", item[2])
            end
        end
    end)
    if created then catalog:setActiveSources({created}) end
end

Tasks.startAsyncTask(function()
    local ok, err = Tasks.pcall(run)
    if not ok then Dialogs.message("Prelight could not finish", tostring(err), "critical") end
end)
