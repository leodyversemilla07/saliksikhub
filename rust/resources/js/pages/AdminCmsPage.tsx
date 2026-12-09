import { Form, Link } from '@inertiajs/react';
import AccountField from '@/components/AccountField';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import JournalLayout, { type Journal } from '@/layouts/JournalLayout';
import type { CmsPageRecord } from './AdminCmsPages';

type Section = {
    id: number;
    name: string;
    kind: string;
    content: Record<string, unknown> | null;
    settings: Record<string, unknown> | null;
    position: number;
    is_visible: boolean;
};

const pageTypes = [
    ['custom', 'Custom page'],
    ['home', 'Home'],
    ['about', 'About'],
    ['editorial_board', 'Editorial board'],
    ['submission_guidelines', 'Submission guidelines'],
    ['contact', 'Contact'],
];

export default function AdminCmsPage({
    journal,
    page,
    sections,
}: {
    journal: Journal;
    page: CmsPageRecord | null;
    sections: Section[];
}) {
    const base = `/admin/journals/${journal.id}/cms/pages`;
    const path = page ? `${base}/${page.id}` : base;
    const title = page ? 'Edit CMS page' : 'New CMS page';

    return (
        <JournalLayout journal={journal} title={title}>
            <Link href={base} className="text-sm underline">
                CMS pages
            </Link>
            <h1 className="mb-8 mt-4 font-serif text-5xl">{title}</h1>
            <Form action={path} method={page ? 'put' : 'post'} className="grid max-w-2xl gap-5">
                {({ processing, errors }) => (
                    <>
                        <AccountField
                            name="title"
                            label="Title"
                            defaultValue={page?.title}
                            maxLength={255}
                            required
                            error={errors.title}
                        />
                        <AccountField
                            name="slug"
                            label="URL slug"
                            defaultValue={page?.slug}
                            maxLength={255}
                            error={errors.slug}
                        />
                        <label className="grid gap-2 text-sm">
                            Page type
                            <select
                                className="rounded-md border bg-background px-3 py-2"
                                name="kind"
                                defaultValue={page?.kind ?? 'custom'}
                            >
                                {pageTypes.map(([value, label]) => (
                                    <option key={value} value={value}>
                                        {label}
                                    </option>
                                ))}
                            </select>
                            {errors.kind && (
                                <span role="alert" className="text-destructive">
                                    {errors.kind}
                                </span>
                            )}
                        </label>
                        <AccountField
                            name="meta_description"
                            label="Meta description"
                            defaultValue={page?.meta_description ?? ''}
                            maxLength={500}
                            error={errors.meta_description}
                        />
                        <AccountField
                            name="meta_keywords"
                            label="Meta keywords"
                            defaultValue={page?.meta_keywords ?? ''}
                            maxLength={255}
                            error={errors.meta_keywords}
                        />
                        <AccountField
                            type="number"
                            name="menu_order"
                            label="Menu position"
                            defaultValue={page ? String(page.menu_order) : undefined}
                            min={0}
                            error={errors.menu_order}
                        />
                        <label className="flex items-center gap-2 text-sm">
                            <input type="checkbox" name="is_published" value="1" defaultChecked={page?.is_published} />{' '}
                            Publish page
                        </label>
                        <label className="flex items-center gap-2 text-sm">
                            <input
                                type="checkbox"
                                name="show_in_menu"
                                value="1"
                                defaultChecked={page?.show_in_menu ?? true}
                            />{' '}
                            Show in menu
                        </label>
                        <Button type="submit" disabled={processing} className="w-fit">
                            Save page
                        </Button>
                    </>
                )}
            </Form>
            {page && (
                <section className="mt-10 grid gap-5 border-t pt-8">
                    <h2 className="font-serif text-3xl">Page sections</h2>
                    {sections.map((section) => (
                        <SectionEditor key={section.id} base={`${path}/sections`} section={section} />
                    ))}
                    <SectionEditor base={`${path}/sections`} />
                </section>
            )}
            {page && page.kind !== 'home' && (
                <Form
                    action={path}
                    method="delete"
                    onBefore={() => window.confirm('Delete this page and its sections?')}
                    className="mt-10 border-t pt-6"
                >
                    {({ processing }) => (
                        <Button type="submit" variant="destructive" disabled={processing}>
                            Delete page
                        </Button>
                    )}
                </Form>
            )}
        </JournalLayout>
    );
}

function SectionEditor({ base, section }: { base: string; section?: Section }) {
    const path = section ? `${base}/${section.id}` : base;

    return (
        <Card className="max-w-3xl">
            <CardHeader>
                <CardTitle>{section?.name ?? 'Add a section'}</CardTitle>
            </CardHeader>
            <CardContent>
                <Form
                    action={path}
                    method={section ? 'put' : 'post'}
                    resetOnSuccess={section ? [] : ['name', 'content', 'settings', 'position']}
                    className="grid gap-4"
                >
                    {({ processing, errors }) => (
                        <>
                            <AccountField
                                name="name"
                                label="Section name"
                                defaultValue={section?.name}
                                required
                                error={errors.name}
                            />
                            <AccountField
                                name="kind"
                                label="Section type"
                                defaultValue={section?.kind ?? 'text'}
                                required
                                error={errors.kind}
                            />
                            <AccountField
                                name="position"
                                label="Position"
                                type="number"
                                min={0}
                                defaultValue={section ? String(section.position) : undefined}
                                error={errors.position}
                            />
                            <label className="grid gap-2 text-sm">
                                Content (JSON)
                                <textarea
                                    className="rounded-md border bg-background p-3 font-mono"
                                    name="content"
                                    rows={5}
                                    defaultValue={JSON.stringify(section?.content ?? { title: '', body: '' }, null, 2)}
                                />
                                {errors.content && (
                                    <span role="alert" className="text-destructive">
                                        {errors.content}
                                    </span>
                                )}
                            </label>
                            <label className="grid gap-2 text-sm">
                                Settings (JSON)
                                <textarea
                                    className="rounded-md border bg-background p-3 font-mono"
                                    name="settings"
                                    rows={3}
                                    defaultValue={JSON.stringify(section?.settings ?? {}, null, 2)}
                                />
                                {errors.settings && (
                                    <span role="alert" className="text-destructive">
                                        {errors.settings}
                                    </span>
                                )}
                            </label>
                            <label className="flex items-center gap-2 text-sm">
                                <input
                                    type="checkbox"
                                    name="is_visible"
                                    value="1"
                                    defaultChecked={section?.is_visible ?? true}
                                />{' '}
                                Show section
                            </label>
                            <Button type="submit" disabled={processing} className="w-fit">
                                {section ? 'Save section' : 'Add section'}
                            </Button>
                        </>
                    )}
                </Form>
                {section && (
                    <Form
                        action={path}
                        method="delete"
                        className="mt-4"
                        onBefore={() => window.confirm('Delete this section?')}
                    >
                        {({ processing }) => (
                            <Button type="submit" variant="outline" disabled={processing}>
                                Delete section
                            </Button>
                        )}
                    </Form>
                )}
            </CardContent>
        </Card>
    );
}
