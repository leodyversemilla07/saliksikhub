import { Form, Link } from '@inertiajs/react';
import AccountField from '@/components/AccountField';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import JournalLayout, { type Journal } from '@/layouts/JournalLayout';

type MenuItem = {
    id: number;
    parent_id: number | null;
    label: string;
    url: string | null;
    journal_page_id: number | null;
    location: string;
    position: number;
    is_active: boolean;
    open_in_new_tab: boolean;
};
type Page = { id: number; title: string; slug: string; is_published: boolean };

export default function AdminMenus({ journal, items, pages }: { journal: Journal; items: MenuItem[]; pages: Page[] }) {
    const path = `/admin/journals/${journal.id}/cms/menus`;
    const roots = items.filter((item) => item.parent_id === null);
    return (
        <JournalLayout journal={journal} title="Navigation menus">
            <Link href="/admin" className="text-sm underline">
                Journal administration
            </Link>
            <h1 className="mb-8 mt-4 font-serif text-5xl">Navigation menus</h1>
            <div className="grid max-w-4xl gap-5">
                <MenuEditor path={path} pages={pages} roots={roots} />
                {items.map((item) => (
                    <MenuEditor key={item.id} path={path} pages={pages} roots={roots} item={item} />
                ))}
            </div>
        </JournalLayout>
    );
}

function MenuEditor({ path, pages, roots, item }: { path: string; pages: Page[]; roots: MenuItem[]; item?: MenuItem }) {
    const action = item ? `${path}/${item.id}` : path;
    const parent = roots.find((entry) => entry.id === item?.parent_id);
    return (
        <Card>
            <CardHeader>
                <CardTitle>{item?.label ?? 'Add a navigation link'}</CardTitle>
                {parent && <p className="text-sm text-muted-foreground">Submenu of {parent.label}</p>}
            </CardHeader>
            <CardContent>
                <Form
                    action={action}
                    method={item ? 'put' : 'post'}
                    resetOnSuccess={item ? [] : ['label', 'url', 'journal_page_id', 'parent_id', 'position']}
                    className="grid gap-4"
                >
                    {({ errors, processing }) => (
                        <>
                            <AccountField
                                name="label"
                                label="Label"
                                defaultValue={item?.label}
                                required
                                maxLength={255}
                                error={errors.label}
                            />
                            <label className="grid gap-2 text-sm">
                                CMS page
                                <select
                                    className="rounded-md border bg-background px-3 py-2"
                                    name="journal_page_id"
                                    defaultValue={item?.journal_page_id ?? ''}
                                >
                                    <option value="">No linked page</option>
                                    {pages.map((page) => (
                                        <option key={page.id} value={page.id}>
                                            {page.title}
                                            {page.is_published ? '' : ' (draft)'}
                                        </option>
                                    ))}
                                </select>
                                {errors.journal_page_id && (
                                    <span role="alert" className="text-destructive">
                                        {errors.journal_page_id}
                                    </span>
                                )}
                            </label>
                            <AccountField
                                name="url"
                                label="URL (overrides the linked page)"
                                defaultValue={item?.url ?? ''}
                                placeholder="/archives"
                                maxLength={500}
                                error={errors.url}
                            />
                            <div className="grid gap-4 sm:grid-cols-2">
                                <label className="grid gap-2 text-sm">
                                    Location
                                    <select
                                        name="location"
                                        defaultValue={item?.location ?? 'header'}
                                        className="rounded-md border bg-background px-3 py-2"
                                    >
                                        <option value="header">Header</option>
                                        <option value="footer">Footer</option>
                                        <option value="both">Header and footer</option>
                                    </select>
                                    {errors.location && (
                                        <span role="alert" className="text-destructive">
                                            {errors.location}
                                        </span>
                                    )}
                                </label>
                                <AccountField
                                    name="position"
                                    label="Position"
                                    type="number"
                                    min={0}
                                    defaultValue={item ? String(item.position) : undefined}
                                    error={errors.position}
                                />
                            </div>
                            {!item && (
                                <label className="grid gap-2 text-sm">
                                    Parent item
                                    <select name="parent_id" className="rounded-md border bg-background px-3 py-2">
                                        <option value="">Top level</option>
                                        {roots.map((root) => (
                                            <option key={root.id} value={root.id}>
                                                {root.label}
                                            </option>
                                        ))}
                                    </select>
                                    {errors.parent_id && (
                                        <span role="alert" className="text-destructive">
                                            {errors.parent_id}
                                        </span>
                                    )}
                                </label>
                            )}
                            <label className="grid gap-2 text-sm">
                                Visibility
                                <select
                                    name="is_active"
                                    defaultValue={item?.is_active === false ? '0' : '1'}
                                    className="rounded-md border bg-background px-3 py-2"
                                >
                                    <option value="1">Visible</option>
                                    <option value="0">Hidden</option>
                                </select>
                            </label>
                            <label className="flex items-center gap-2 text-sm">
                                <input
                                    type="checkbox"
                                    name="open_in_new_tab"
                                    value="1"
                                    defaultChecked={item?.open_in_new_tab}
                                />{' '}
                                Open in a new tab
                            </label>
                            <Button type="submit" disabled={processing} className="w-fit">
                                {item ? 'Save link' : 'Add link'}
                            </Button>
                        </>
                    )}
                </Form>
                {item && (
                    <div className="mt-6 flex flex-wrap items-end gap-4 border-t pt-4">
                        <Form action={`${path}/reorder`} method="post" className="flex flex-wrap items-end gap-3">
                            {({ errors, processing }) => (
                                <>
                                    <input type="hidden" name="items[0][id]" value={item.id} />
                                    <input type="hidden" name="items[0][order]" value={item.position} />
                                    <label className="grid gap-2 text-sm">
                                        Move to
                                        <select
                                            name="items[0][parent_id]"
                                            defaultValue={item.parent_id ?? ''}
                                            className="rounded-md border bg-background px-3 py-2"
                                        >
                                            <option value="">Top level</option>
                                            {roots
                                                .filter((root) => root.id !== item.id)
                                                .map((root) => (
                                                    <option key={root.id} value={root.id}>
                                                        {root.label}
                                                    </option>
                                                ))}
                                        </select>
                                    </label>
                                    {errors.items && (
                                        <span role="alert" className="text-sm text-destructive">
                                            {errors.items}
                                        </span>
                                    )}
                                    <Button type="submit" variant="outline" disabled={processing}>
                                        Move link
                                    </Button>
                                </>
                            )}
                        </Form>
                        <Form
                            action={action}
                            method="delete"
                            onBefore={() => window.confirm('Delete this link and its submenu items?')}
                        >
                            {({ processing }) => (
                                <Button type="submit" variant="destructive" disabled={processing}>
                                    Delete link
                                </Button>
                            )}
                        </Form>
                    </div>
                )}
            </CardContent>
        </Card>
    );
}
