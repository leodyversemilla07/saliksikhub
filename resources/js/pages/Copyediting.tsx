import { Form, Link } from '@inertiajs/react';
import AccountField from '@/components/AccountField';
import { Badge } from '@/components/ui/badge';
import { Button, buttonVariants } from '@/components/ui/button';
import EditorialWorkspace, { type EditorialSubmission } from '@/layouts/EditorialWorkspace';
import type { Journal } from '@/layouts/JournalLayout';

type Editor = { id: number; name: string };
type FileRecord = { id: number; name: string; is_final: boolean; handed_off_at: string | null };

export default function Copyediting({
    journal,
    manuscript,
    assignee,
    canAssign,
    canEdit,
    editors,
    files,
}: {
    journal: Journal;
    manuscript: EditorialSubmission;
    assignee: Editor | null;
    canAssign: boolean;
    canEdit: boolean;
    editors: Editor[];
    files: FileRecord[];
}) {
    const base = `/editor/manuscripts/${manuscript.id}`;
    const path = `${base}/copyediting`;
    const assigning = canAssign && ['accepted', 'in_copyediting'].includes(manuscript.status);
    const editing = canEdit && manuscript.status === 'in_copyediting' && assignee !== null;
    const finalFiles = files.filter((file) => file.is_final);
    return (
        <EditorialWorkspace journal={journal} manuscript={manuscript} section="copyediting" title="Copyediting">
            <div className="grid max-w-2xl gap-6">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <p className="text-sm">{assignee ? `Copyeditor · ${assignee.name}` : 'No copyeditor assigned'}</p>
                    <Link
                        href={`${base}/discussions?stage=copyediting`}
                        className={buttonVariants({ variant: 'outline', size: 'sm' })}
                    >
                        Author queries
                    </Link>
                </div>
                {assigning && (
                    <Form action={`${path}/assignee`} method="post" className="grid gap-3 rounded-lg border p-4">
                        {({ errors, processing }) => (
                            <>
                                <label className="grid gap-2 text-sm">
                                    Copyeditor
                                    <select
                                        required
                                        name="copyeditor_id"
                                        defaultValue={assignee?.id ?? ''}
                                        className="rounded-md border bg-background p-2"
                                    >
                                        <option value="">Select an editor</option>
                                        {editors.map((editor) => (
                                            <option key={editor.id} value={editor.id}>
                                                {editor.name}
                                            </option>
                                        ))}
                                    </select>
                                    {errors.copyeditor_id && (
                                        <span role="alert" className="text-destructive">
                                            {errors.copyeditor_id}
                                        </span>
                                    )}
                                </label>
                                <Button type="submit" className="w-fit" disabled={processing}>
                                    Assign copyeditor
                                </Button>
                            </>
                        )}
                    </Form>
                )}
                <section className="grid gap-3">
                    <h3 className="font-semibold">Copyedited files</h3>
                    {files.length > 0 ? (
                        <ul className="grid gap-2">
                            {files.map((file) => (
                                <li
                                    key={file.id}
                                    className="flex flex-wrap items-center justify-between gap-2 rounded-md border p-3 text-sm"
                                >
                                    <a className="wrap-break-word underline" href={`${path}/files/${file.id}`}>
                                        {file.name}
                                    </a>
                                    <Badge variant="outline">
                                        {file.handed_off_at ? 'Sent to production' : file.is_final ? 'Final' : 'Draft'}
                                    </Badge>
                                </li>
                            ))}
                        </ul>
                    ) : (
                        <p className="text-sm text-muted-foreground">No copyedited files yet.</p>
                    )}
                    {editing && (
                        <Form
                            action={`${path}/files`}
                            method="post"
                            resetOnSuccess
                            className="grid gap-3 rounded-lg border p-4"
                        >
                            {({ errors, processing }) => (
                                <>
                                    <AccountField
                                        label="Copyedited file (DOCX or PDF)"
                                        type="file"
                                        name="file"
                                        accept=".docx,.pdf"
                                        required
                                        error={errors.file}
                                    />
                                    <label className="grid gap-2 text-sm">
                                        File version
                                        <select name="is_final" className="rounded-md border bg-background p-2">
                                            <option value="0">Draft</option>
                                            <option value="1">Final</option>
                                        </select>
                                    </label>
                                    <Button type="submit" className="w-fit" disabled={processing}>
                                        Upload copyedited file
                                    </Button>
                                </>
                            )}
                        </Form>
                    )}
                </section>
                {editing && finalFiles.length > 0 && (
                    <Form action={`${path}/handoff`} method="post" className="grid gap-3 rounded-lg border p-4">
                        {({ errors, processing }) => (
                            <>
                                <label className="grid gap-2 text-sm">
                                    Final file for production
                                    <select required name="file_id" className="rounded-md border bg-background p-2">
                                        {finalFiles.map((file) => (
                                            <option key={file.id} value={file.id}>
                                                {file.name}
                                            </option>
                                        ))}
                                    </select>
                                </label>
                                {errors.file_id && (
                                    <p role="alert" className="text-sm text-destructive">
                                        {errors.file_id}
                                    </p>
                                )}
                                <Button type="submit" className="w-fit" disabled={processing}>
                                    Send to production
                                </Button>
                            </>
                        )}
                    </Form>
                )}
            </div>
        </EditorialWorkspace>
    );
}
