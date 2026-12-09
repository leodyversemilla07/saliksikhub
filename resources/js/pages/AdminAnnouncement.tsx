import { Form, Link } from '@inertiajs/react';
import AccountField from '@/components/AccountField';
import { Button } from '@/components/ui/button';
import JournalLayout, { type Journal } from '@/layouts/JournalLayout';
import type { AnnouncementRecord } from './AdminAnnouncements';

export default function AdminAnnouncement({
    journal,
    announcement,
}: {
    journal: Journal;
    announcement: AnnouncementRecord | null;
}) {
    const title = announcement ? 'Edit announcement' : 'New announcement';
    const path = announcement ? `/admin/announcements/${announcement.id}` : '/admin/announcements';
    return (
        <JournalLayout journal={journal} title={title}>
            <Link href="/admin/announcements" className="text-sm underline">
                Manage announcements
            </Link>
            <h1 className="mb-8 mt-4 font-serif text-5xl">{title}</h1>
            <Form action={path} method={announcement ? 'put' : 'post'} className="grid max-w-2xl gap-5">
                {({ processing, errors }) => (
                    <>
                        <AccountField
                            name="title"
                            label="Title"
                            defaultValue={announcement?.title}
                            maxLength={255}
                            required
                            error={errors.title}
                        />
                        <label className="grid gap-2 text-sm">
                            Type
                            <select
                                className="rounded-md border bg-background px-3 py-2"
                                name="kind"
                                defaultValue={announcement?.kind ?? 'general'}
                            >
                                <option value="general">General</option>
                                <option value="call_for_papers">Call for papers</option>
                                <option value="event">Event</option>
                                <option value="maintenance">Maintenance</option>
                                <option value="policy">Policy update</option>
                            </select>
                            {errors.kind && (
                                <span role="alert" className="text-destructive">
                                    {errors.kind}
                                </span>
                            )}
                        </label>
                        <label className="grid gap-2 text-sm">
                            Excerpt
                            <textarea
                                className="rounded-md border bg-background p-3"
                                name="excerpt"
                                rows={3}
                                maxLength={500}
                                defaultValue={announcement?.excerpt ?? ''}
                            />
                        </label>
                        <label className="grid gap-2 text-sm">
                            Content
                            <textarea
                                className="rounded-md border bg-background p-3"
                                name="content"
                                rows={8}
                                defaultValue={announcement?.content}
                                required
                            />
                            {errors.content && (
                                <span role="alert" className="text-destructive">
                                    {errors.content}
                                </span>
                            )}
                        </label>
                        <div className="grid gap-4 sm:grid-cols-2">
                            <AccountField
                                name="published_at"
                                type="datetime-local"
                                label="Publish date (UTC)"
                                defaultValue={announcement?.published_at?.slice(0, 16) ?? ''}
                                error={errors.published_at}
                            />
                            <AccountField
                                name="expires_at"
                                type="datetime-local"
                                label="Expiry date (UTC)"
                                defaultValue={announcement?.expires_at?.slice(0, 16) ?? ''}
                                error={errors.expires_at}
                            />
                        </div>
                        <label className="flex items-center gap-2 text-sm">
                            <input
                                type="checkbox"
                                name="is_published"
                                value="1"
                                defaultChecked={announcement?.is_published}
                            />{' '}
                            Publish
                        </label>
                        <label className="flex items-center gap-2 text-sm">
                            <input
                                type="checkbox"
                                name="is_pinned"
                                value="1"
                                defaultChecked={announcement?.is_pinned}
                            />{' '}
                            Pin announcement
                        </label>
                        <Button type="submit" disabled={processing} className="w-fit">
                            Save announcement
                        </Button>
                    </>
                )}
            </Form>
            {announcement && (
                <Form
                    action={path}
                    method="delete"
                    className="mt-6"
                    onBefore={() => window.confirm('Delete this announcement?')}
                >
                    {({ processing }) => (
                        <Button type="submit" variant="destructive" disabled={processing}>
                            Delete announcement
                        </Button>
                    )}
                </Form>
            )}
        </JournalLayout>
    );
}
