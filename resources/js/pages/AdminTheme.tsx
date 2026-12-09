import { Form, Link } from '@inertiajs/react';
import AccountField from '@/components/AccountField';
import { Button, buttonVariants } from '@/components/ui/button';
import type { Theme } from '@/layouts/JournalAppearance';
import JournalLayout, { type Journal } from '@/layouts/JournalLayout';

const colorLabels: Record<string, string> = {
    primary: 'Primary',
    primary_foreground: 'Primary text',
    secondary: 'Secondary',
    secondary_foreground: 'Secondary text',
    accent: 'Accent',
    background: 'Background',
    foreground: 'Text',
    muted: 'Muted background',
    muted_foreground: 'Muted text',
    border: 'Border',
};

export default function AdminTheme({ journal, theme, fonts }: { journal: Journal; theme: Theme; fonts: string[] }) {
    const path = `/admin/journals/${journal.id}/cms/theme`;
    return (
        <JournalLayout journal={journal} title="Journal theme">
            <Link href="/admin" className="text-sm underline">
                Journal administration
            </Link>
            <h1 className="mb-8 mt-4 font-serif text-5xl">Journal theme</h1>
            <Form action={path} method="put" className="grid max-w-3xl gap-6">
                {({ errors, processing }) => (
                    <>
                        <fieldset className="grid gap-4 rounded-md border p-5 sm:grid-cols-2">
                            <legend className="px-2 font-semibold">Colors</legend>
                            {Object.entries(theme.colors).map(([key, value]) => (
                                <label key={key} className="grid gap-2 text-sm">
                                    {colorLabels[key]}
                                    <input
                                        name={`colors[${key}]`}
                                        type="color"
                                        defaultValue={value}
                                        className="h-10 w-full rounded-md border bg-background p-1"
                                    />
                                    {errors[`colors.${key}`] && (
                                        <span className="text-destructive" role="alert">
                                            {errors[`colors.${key}`]}
                                        </span>
                                    )}
                                </label>
                            ))}
                        </fieldset>
                        <fieldset className="grid gap-4 rounded-md border p-5 sm:grid-cols-2">
                            <legend className="px-2 font-semibold">Typography</legend>
                            {(
                                [
                                    ['font_family', 'Body font'],
                                    ['heading_font', 'Heading font'],
                                ] as const
                            ).map(([key, label]) => (
                                <label key={key} className="grid gap-2 text-sm">
                                    {label}
                                    <select
                                        name={`typography[${key}]`}
                                        defaultValue={theme.typography[key]}
                                        className="rounded-md border bg-background px-3 py-2"
                                    >
                                        {fonts.map((font) => (
                                            <option key={font} value={font}>
                                                {font}
                                            </option>
                                        ))}
                                    </select>
                                    {errors[`typography.${key}`] && (
                                        <span className="text-destructive" role="alert">
                                            {errors[`typography.${key}`]}
                                        </span>
                                    )}
                                </label>
                            ))}
                            <AccountField
                                name="typography[base_size]"
                                label="Base size"
                                defaultValue={theme.typography.base_size}
                                placeholder="16px"
                                error={errors['typography.base_size']}
                            />
                        </fieldset>
                        <fieldset className="grid gap-4 rounded-md border p-5 sm:grid-cols-2">
                            <legend className="px-2 font-semibold">Layout and branding</legend>
                            <label className="grid gap-2 text-sm">
                                Header
                                <select
                                    name="layout[header_style]"
                                    defaultValue={theme.layout.header_style}
                                    className="rounded-md border bg-background px-3 py-2"
                                >
                                    <option value="default">Default</option>
                                    <option value="centered">Centered</option>
                                    <option value="minimal">Minimal</option>
                                </select>
                                {errors['layout.header_style'] && (
                                    <span className="text-destructive" role="alert">
                                        {errors['layout.header_style']}
                                    </span>
                                )}
                            </label>
                            <label className="grid gap-2 text-sm">
                                Footer
                                <select
                                    name="layout[footer_style]"
                                    defaultValue={theme.layout.footer_style}
                                    className="rounded-md border bg-background px-3 py-2"
                                >
                                    <option value="default">Default</option>
                                    <option value="minimal">Minimal</option>
                                    <option value="expanded">Expanded</option>
                                </select>
                                {errors['layout.footer_style'] && (
                                    <span className="text-destructive" role="alert">
                                        {errors['layout.footer_style']}
                                    </span>
                                )}
                            </label>
                            <AccountField
                                name="layout[max_width]"
                                label="Content width"
                                defaultValue={theme.layout.max_width}
                                placeholder="1280px"
                                error={errors['layout.max_width']}
                            />
                            <label className="grid gap-2 text-sm">
                                Journal name in header
                                <select
                                    name="branding[show_journal_name]"
                                    defaultValue={theme.branding.show_journal_name ? '1' : '0'}
                                    className="rounded-md border bg-background px-3 py-2"
                                >
                                    <option value="1">Show</option>
                                    <option value="0">Hide</option>
                                </select>
                            </label>
                            <label className="grid gap-2 text-sm">
                                Institution logo in header
                                <select
                                    name="branding[show_institution_logo]"
                                    defaultValue={theme.branding.show_institution_logo ? '1' : '0'}
                                    className="rounded-md border bg-background px-3 py-2"
                                >
                                    <option value="1">Show</option>
                                    <option value="0">Hide</option>
                                </select>
                            </label>
                        </fieldset>
                        <div className="flex flex-wrap items-center gap-3">
                            <Button type="submit" disabled={processing}>
                                Save theme
                            </Button>
                            <a
                                className={buttonVariants({ variant: 'outline' })}
                                href={`${path}/preview.css`}
                                target="_blank"
                                rel="noreferrer"
                            >
                                View theme CSS
                            </a>
                        </div>
                    </>
                )}
            </Form>
            <Form
                action={`${path}/favicon`}
                method="post"
                resetOnSuccess={['favicon']}
                className="mt-8 grid max-w-3xl gap-4 border-t pt-6"
            >
                {({ errors, processing }) => (
                    <>
                        {theme.branding.favicon_url && (
                            <img src={theme.branding.favicon_url} className="size-8" alt="Current favicon" />
                        )}
                        <AccountField
                            name="favicon"
                            label="Favicon (PNG or ICO, up to 512 KB)"
                            type="file"
                            accept=".png,.ico"
                            required
                            error={errors.favicon}
                        />
                        <Button type="submit" disabled={processing} variant="outline" className="w-fit">
                            Upload favicon
                        </Button>
                    </>
                )}
            </Form>
            <Form
                action={`${path}/reset`}
                method="post"
                onBefore={() => window.confirm('Reset this journal’s theme and favicon?')}
                className="mt-8"
            >
                {({ processing }) => (
                    <Button type="submit" disabled={processing} variant="destructive">
                        Reset theme
                    </Button>
                )}
            </Form>
        </JournalLayout>
    );
}
