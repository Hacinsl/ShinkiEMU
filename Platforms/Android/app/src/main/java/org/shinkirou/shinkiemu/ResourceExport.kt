package org.shinkirou.shinkiemu

import android.content.ContentResolver
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.DocumentsContract as Docs
import java.io.File
import java.util.UUID
import org.json.JSONArray

/** Browser output uses a transient picker grant, independent of the library's read grant. */
internal object ResourceExport {
    private const val DIRECTORY = Docs.Document.MIME_TYPE_DIR
    private const val EXTERNAL = "com.android.externalstorage.documents"

    private fun protect(resolver: ContentResolver, parent: Uri, game: String) {
        val source = Uri.parse(game)
        val id = Docs.getDocumentId(parent)
        if (source.scheme == "content") {
            if (source.authority != parent.authority) return
            val gameId = if (source.pathSegments.size == 4) Docs.getDocumentId(source)
                else Docs.getTreeDocumentId(source)
            require(id != gameId)
            if (parent.authority == EXTERNAL) {
                require(!id.startsWith(gameId.trimEnd('/') + "/", ignoreCase = true))
                require(!id.equals(gameId, ignoreCase = true))
            } else {
                check(Build.VERSION.SDK_INT >= 29)
                val gameDoc = Docs.buildDocumentUriUsingTree(source, gameId)
                require(!Docs.isChildDocument(resolver, gameDoc, parent))
            }
        } else if (parent.authority == EXTERNAL) {
            val volume = id.substringBefore(':')
            val root = if (volume == "primary") Environment.getExternalStorageDirectory()
                else File("/storage", volume)
            val chosen = File(root, id.substringAfter(':')).canonicalFile
            val original = File(game).canonicalFile.let { if (it.isFile) checkNotNull(it.parentFile) else it }
            require(!chosen.toPath().startsWith(original.toPath()))
        }
    }

    private fun find(resolver: ContentResolver, parent: Uri, name: String): Pair<Uri, Boolean>? {
        val children = Docs.buildChildDocumentsUriUsingTree(parent, Docs.getDocumentId(parent))
        val fields = arrayOf(Docs.Document.COLUMN_DISPLAY_NAME, Docs.Document.COLUMN_DOCUMENT_ID,
            Docs.Document.COLUMN_MIME_TYPE)
        checkNotNull(resolver.query(children, fields, null, null, null)).use { rows ->
            while (rows.moveToNext()) {
                if (rows.getString(0) == name) {
                    return Docs.buildDocumentUriUsingTree(parent, rows.getString(1)) to
                        (rows.getString(2) == DIRECTORY)
                }
            }
        }
        return null
    }

    /** Returns an fd and a ticket for completion after Rust finishes streaming. */
    fun begin(resolver: ContentResolver, root: String, game: String, path: String, policy: Int): String {
        val tree = Uri.parse(root)
        require(tree.scheme == "content" && Docs.isTreeUri(tree))
        var parent = Docs.buildDocumentUriUsingTree(tree, Docs.getTreeDocumentId(tree))
        val parts = path.split('/')
        parts.forEach(ShinkiPlatformBridge::validateName)
        protect(resolver, parent, game)
        for (part in parts.dropLast(1)) {
            val existing = find(resolver, parent, part)
            parent = if (existing == null) checkNotNull(Docs.createDocument(resolver, parent, DIRECTORY, part))
                else existing.first.also { require(existing.second) }
            protect(resolver, parent, game)
        }

        val name = parts.last()
        // CREATE_DOCUMENT resolves duplicate names itself. Skip/replace need an exact match.
        val old = if (policy == 0) null else find(resolver, parent, name)
        if (old != null && policy == 1) return ""
        require(old?.second != true)
        val outputName = if (old == null) name else "shinki-" + UUID.randomUUID() + ".part"
        val doc = checkNotNull(Docs.createDocument(resolver, parent, "application/octet-stream", outputName))
        try {
            val ticket = JSONArray().put(doc.toString()).put(old?.first?.toString() ?: "").put(name)
            checkNotNull(resolver.openFileDescriptor(doc, "w")).use {
                return it.detachFd().toString() + ":" + ticket.toString()
            }
        } catch (e: Exception) {
            runCatching { Docs.deleteDocument(resolver, doc) }
            throw e
        }
    }

    fun finish(resolver: ContentResolver, raw: String, commit: Boolean) {
        val ticket = JSONArray(raw)
        val doc = Uri.parse(ticket.getString(0))
        if (!commit) {
            check(Docs.deleteDocument(resolver, doc))
            return
        }
        if (ticket.getString(1).isEmpty()) return
        val old = Uri.parse(ticket.getString(1))
        val name = ticket.getString(2)
        val backup = try {
            checkNotNull(Docs.renameDocument(resolver, old, "shinki-" + UUID.randomUUID() + ".bak"))
        } catch (e: Exception) {
            runCatching { Docs.deleteDocument(resolver, doc) }
            throw e
        }
        try {
            checkNotNull(Docs.renameDocument(resolver, doc, name))
        } catch (e: Exception) {
            runCatching { Docs.renameDocument(resolver, backup, name) }
            runCatching { Docs.deleteDocument(resolver, doc) }
            throw e
        }
        check(Docs.deleteDocument(resolver, backup))
    }
}
